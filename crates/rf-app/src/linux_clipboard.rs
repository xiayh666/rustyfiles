//! Native Linux file selections. Read the desktop on Paste, never the last in-process
//! selection on its own. A plain string which looks like a path is still just text.
use gpui::{App, ClipboardEntry, ClipboardItem, ClipboardString, ExternalPaths};
use rf_win::fileops::Transfer;
use std::path::PathBuf;

const CUT: &str = "linux-files:cut";
const COPY: &str = "linux-files:copy";
const EXTRACTING: &str = "linux-files:extracting";

fn item(paths: &[PathBuf], kind: Transfer) -> ClipboardItem {
    let text = paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\n");
    let marker = if kind == Transfer::Move { CUT } else { COPY };
    ClipboardItem { entries: vec![
        ClipboardEntry::ExternalPaths(ExternalPaths(paths.iter().cloned().collect())),
        ClipboardEntry::String(ClipboardString { text, metadata: Some(marker.into()) }),
    ] }
}

pub(crate) fn publish(cx: &mut App, paths: &[PathBuf], kind: Transfer) {
    if paths.is_empty() || paths.iter().any(|p| !p.is_absolute() || p.file_name().is_none()) {
        return;
    }
    crate::cut_marks::cutting((kind == Transfer::Move).then_some(paths));
    // On Linux set_files only copies to memory, with no platform I/O. Do it before
    // publishing: a quick paste must not race an out-of-order background write.
    if let Err(e) = rf_win::clipboard::set_files(0, paths, kind) {
        crate::cut_marks::cutting(None);
        log::warn!("clipboard: {e:#}");
        return;
    }
    crate::cut_marks::written(paths);
    cx.write_to_clipboard(item(paths, kind));
    cx.refresh_windows();
}

// Keep a copy being extracted separate from an ordinary, superseded file copy.
static EXTRACTING_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub(crate) fn extracting() -> bool {
    EXTRACTING_SEQ.load(std::sync::atomic::Ordering::Relaxed) == rf_win::clipboard::sequence()
}

fn marker(item: &ClipboardItem) -> Option<&str> {
    item.entries().iter().find_map(|entry| match entry {
        ClipboardEntry::String(s) => s.metadata.as_deref(),
        _ => None,
    })
}

type Selection = (Vec<PathBuf>, Transfer);

fn resolve(item: Option<ClipboardItem>, cached: Option<Selection>) -> Option<Selection> {
    let item = item?;
    let mark = marker(&item);
    if mark == Some(EXTRACTING) {
        return cached.filter(|(_, kind)| *kind == Transfer::Copy);
    }
    let paths = item.entries().iter().find_map(|entry| match entry {
        ClipboardEntry::ExternalPaths(paths) if !paths.paths().is_empty() => Some(paths.paths()),
        _ => None,
    })?;
    if matches!(mark, Some(CUT | COPY)) {
        // An Esc or a finished move invalidates our private cut. External MIME
        // data never carries this metadata, even when restored by a clipboard manager.
        let kind = if mark == Some(CUT) { Transfer::Move } else { Transfer::Copy };
        return cached.filter(|(p, k)| p == paths && *k == kind);
    }
    // A third-party URI list may request a cut. Never remove its originals here.
    Some((paths.to_vec(), Transfer::Copy))
}

pub(crate) fn request(cx: &mut App, tx: futures::channel::oneshot::Sender<Option<Selection>>) {
    let task = cx.read_file_clipboard();
    cx.spawn(async move |_| {
        let item = task.await;
        let clip = resolve(item, rf_win::clipboard::get_files(0).ok().flatten());
        let _ = tx.send(clip);
    }).detach();
}

pub(crate) fn clear_cut(cx: &mut App, paths: Option<&[PathBuf]>) {
    if !cx.file_clipboard_state().1 { return }
    let Some((current, Transfer::Move)) = rf_win::clipboard::get_files(0).ok().flatten() else { return };
    if paths.is_some_and(|p| current != p) { return }
    // An unrelated text or image copy in this process also owns the selection.
    // Only replace a file offer, and only the matching cut.
    if cx.file_clipboard_state().0 {
        cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
    }
}

pub(crate) fn begin_extraction(cx: &mut App) -> futures::channel::oneshot::Sender<Vec<PathBuf>> {
    crate::cut_marks::cutting(None);
    let _ = rf_win::clipboard::clear(0);
    let seq = rf_win::clipboard::sequence();
    EXTRACTING_SEQ.store(seq, std::sync::atomic::Ordering::Relaxed);
    cx.write_to_clipboard(ClipboardItem { entries: vec![
        ClipboardEntry::String(ClipboardString { text: String::new(), metadata: Some(EXTRACTING.into()) }),
    ] });
    let (tx, rx) = futures::channel::oneshot::channel::<Vec<PathBuf>>();
    cx.spawn(async move |cx| {
        let result = rx.await;
        if !extracting() || rf_win::clipboard::sequence() != seq { return }
        EXTRACTING_SEQ.store(0, std::sync::atomic::Ordering::Relaxed);
        let Ok(files) = result else { return };
        let offer = cx.update(|cx| cx.file_clipboard_state().1.then(|| cx.read_file_clipboard()));
        let Some(offer) = offer else { return };
        if offer.await.as_ref().and_then(marker) != Some(EXTRACTING) { return }
        cx.update(|cx| {
            if rf_win::clipboard::sequence() == seq && cx.file_clipboard_state().1 {
                publish(cx, &files, Transfer::Copy);
            }
        });
    }).detach();
    tx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_paste_uses_the_current_selection() {
        let old = vec![PathBuf::from("/tmp/first")];
        let cut = (old.clone(), Transfer::Move);
        let newer = vec![PathBuf::from("/tmp/中 文%#.txt"), PathBuf::from("/tmp/folder")];
        let external = ClipboardItem { entries: vec![ClipboardEntry::ExternalPaths(ExternalPaths(newer.iter().cloned().collect()))] };
        assert_eq!(resolve(Some(external), Some(cut.clone())), Some((newer.clone(), Transfer::Copy)));
        assert_eq!(resolve(None, Some(cut.clone())), None);
        assert_eq!(resolve(Some(ClipboardItem::new_string("/tmp/first".into())), Some(cut.clone())), None);
        assert_eq!(resolve(Some(item(&old, Transfer::Move)), None), None);
        assert_eq!(resolve(Some(item(&newer, Transfer::Move)), Some(cut.clone())), None);
        assert_eq!(resolve(Some(item(&old, Transfer::Move)), Some(cut.clone())), Some(cut));
    }
}
