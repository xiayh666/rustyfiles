# RustyFiles on KDE Plasma

This branch starts at RustyFiles 1.3.4 (`2b7940947639e814be8354182bf47145d4df56d2`).
It targets Linux, with Plasma 6.8 on Wayland as the primary desktop.
Use the build script below to include the companion GPUI changes.

## 快速开始

在 `kde-frosted` 分支的仓库根目录运行以下命令。脚本只在缓存目录创建构建副本，结束时打印可执行文件的位置。它不会替换系统软件包、启动应用或更改桌面设置。

```sh
./tools/kde/build.sh
```

- 主窗口的最小化、最大化和关闭按钮位于标签栏右侧。拖动空白处移动窗口，双击切换最大化。普通窗口使用 20 个逻辑像素的圆角，贴屏边缘保持直角。
- 在“设置 → 外观 → 主题和颜色 → 背景材质”里选择“磨砂玻璃”。透明度可以通过滑块、方向键和 Home / End 调节。背景模糊由桌面合成器提供。
- 同一文件系统内拖动默认移动，按 Ctrl 复制，按 Esc 取消。可在其他应用和 RustyFiles 之间拖放或复制文件。为了保留源文件，从外部拖入或粘贴外部剪切的文件时按复制处理。

## Build

Use a Git checkout, Bash, Git, GNU tar, GNU coreutils, curl, a current stable Rust toolchain with Cargo,
a C/C++ toolchain, lld and pkg-config. The Linux build also needs development headers for XCB,
xkbcommon, xkbcommon-x11, FreeType and Fontconfig. On Debian and Ubuntu these are available as
`libxcb1-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libfreetype-dev` and `libfontconfig1-dev`.
The build has been exercised on x86-64 Linux with Rust 1.100.0.

Run `./tools/kde/build.sh` from the repository root. Set `CARGO_BUILD_JOBS=2` on low-memory machines.
The script copies tracked working files into a new private build tree. It verifies the SHA-256
of each source archive before unpacking and applies three patches there.

| Patch | Purpose |
| --- | --- |
| `gpui-linux.patch` | Native file clipboard and drag sessions, client-side frame clipping and Wayland blur alignment |
| `gpui-pinned-paths.patch` | Resolve font-kit and xim-rs from the verified local sources |
| `app-pinned-paths.patch` | Point Cargo at the patched GPUI and FilmCraft trees and adapt the copied lockfile |

A plain Cargo build from the checkout would use the upstream GPUI revision without these changes.
The repository's Cargo manifests and lockfile stay unchanged. Cargo fetches registry crates as needed
and builds with `--locked`. The first run needs network access unless all sources are available locally.

- `./tools/kde/build.sh --prepare-only` verifies the archives and applies the patches without compiling.
- `./tools/kde/build.sh --offline` uses the source archive cache and Cargo's registry cache.
- `RF_ARCHIVE_DIR` accepts an existing, read-only directory containing `gpui.tar.gz`,
  `filmcraft.tar.gz`, `fontkit.tar.gz` and `xim.tar.gz`. Exact revisions and checksums are in `build.sh`.
- `CARGO_TARGET_DIR` selects a reusable target directory. Otherwise each build gets its own output directory.

To try the result without loading an existing session, run the following in the printed build tree
with the default target directory. This launches the app with a fresh profile.

```sh
RUSTYFILES_MULTI_INSTANCE=1 RUSTYFILES_CONFIG_DIR="$(mktemp -d)" ./out/release/rustyfiles
```

## Desktop behavior

Choose **Frosted glass** in the appearance settings to request compositor blur. The file area retains
a base tint for readability. If the compositor lacks a supported blur protocol or blur is disabled,
the material can appear translucent without blur. A solid background and
`RUSTYFILES_NO_BACKDROP=1` are available. The application does not capture the desktop to simulate blur.

Window controls share the tab strip. Free corners have a 20 logical pixel radius. An active window
has a purple outline, an inactive one a gray outline. These style constants live in
`crates/rf-ui/src/root/frame.rs`. They do not track live edits to the desktop theme.

Use Ctrl+C, Ctrl+X and Ctrl+V for local files and directories. Internal cuts can move files.
Incoming external drops and external cuts are copied to preserve originals. Hold Ctrl during an
internal drag to copy and press Esc to cancel. Test with disposable files before using new workflows.

## Source and credits

RustyFiles is distributed under its MIT license. The GPUI patch applies to
[gelenmedya/rf-gpui at 53f1ec86](https://github.com/gelenmedya/rf-gpui/tree/53f1ec86814bedabd8a926401a0db8a3b95e85cd).
The upstream Apache 2.0 license and copyright notice are included in `GPUI-LICENSE-APACHE`.
The build downloads the pinned source directly from the upstream repositories.

The file-transfer work adapts contributions by
[repires](https://github.com/gelenmedya/rustyfiles/pull/3899),
[denfry](https://github.com/gelenmedya/rustyfiles/pull/4268) and
[brmorillo](https://github.com/gelenmedya/rustyfiles/pull/6452),
including the [GPUI file clipboard](https://github.com/gelenmedya/rf-gpui/pull/5)
and [Wayland drag preview](https://github.com/gelenmedya/rf-gpui/pull/15).
These changes were adapted to the pinned release and extended with X11 drag-out,
external copy safeguards and the KDE window and material changes.
