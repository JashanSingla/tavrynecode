// changelog.flux: the release notes Tavryne Code shows after an update.
//
// Tavryne Code compiles this file in and opens it as a page the first time a new build
// starts, showing every release newer than the build that ran before. The page
// follows Settings > Language.
//
// Format: Markdown inside a few directives, each on its own line.
//   @release YYYY-MM-DD      starts a release (newest first; builds are named by date)
//   @title en: ...           its title in English (and `@title id:` in Indonesian)
//   @en / @id                the Markdown that follows is English / Indonesian
// Lines starting with // before the first @release are comments.

@release 2026-12-21
@title en: Fresh history baseline and release packaging
@title id: Riwayat git baru dan paket rilis
@en
**Fresh main history**: rebuilt the `main` branch history into a clean commit sequence that ends at the current code snapshot. The code in this release matches the previous snapshot. ([`e9f41d3`](https://github.com/JashanSingla/tavrynecode/commit/e9f41d3))
@id
**Riwayat main baru**: riwayat branch `main` disusun ulang menjadi urutan commit yang bersih dan berakhir di snapshot kode saat ini. Kode di rilis ini sama dengan snapshot sebelumnya. ([`e9f41d3`](https://github.com/JashanSingla/tavrynecode/commit/e9f41d3))

@release 2026-12-18
@title en: Chinese UI localization and a title bar fix for fullscreen on macOS
@title id: Lokalisasi UI bahasa Mandarin dan perbaikan title bar saat fullscreen di macOS
@en
**Chinese UI localization**: added a Simplified Chinese (`简体中文`) interface translation for the menus, settings, panels and messages, with automatic Windows and POSIX locale detection and a `简体中文` option in Settings > Language. ([#211](https://github.com/JashanSingla/tavrynecode/pull/211))

**Title bar in fullscreen**: on macOS, native fullscreen no longer leaves an empty gap on the left of the title bar where the window buttons sit in a normal window. On Linux, the left padding in fullscreen is no longer doubled. ([#205](https://github.com/JashanSingla/tavrynecode/pull/205))
@id
**Lokalisasi UI bahasa Mandarin**: menambahkan terjemahan antarmuka Mandarin Sederhana (`简体中文`) untuk menu, pengaturan, panel, dan pesan, lengkap dengan deteksi locale otomatis di Windows dan POSIX serta pilihan `简体中文` di Settings > Language. ([#211](https://github.com/JashanSingla/tavrynecode/pull/211))

**Title bar saat fullscreen**: di macOS, fullscreen bawaan tidak lagi menyisakan celah kosong di kiri title bar, tempat tombol jendela berada saat jendela biasa. Di Linux, padding kiri saat fullscreen tidak lagi dobel. ([#205](https://github.com/JashanSingla/tavrynecode/pull/205))

@release 2026-12-14
@title en: Restricted Mode, hot exit, local history, checked updates, VS Code settings import, Open VSX, Nix, and Liquid glass off by default
@title id: Mode Terbatas, hot exit, riwayat lokal, update yang dicek, impor pengaturan VS Code, Open VSX, Nix, serta Liquid glass mati secara default
@en
**Restricted Mode for new folders**: a folder you have not trusted before opens in Restricted Mode. Tavryne Code does not run Git in it (a repo's `core.fsmonitor` or hooks can run code as soon as Git looks at it), does not use its `.venv` Python, does not run its project tasks such as `npm run` scripts or `gradlew`, and does not start the agent there, because agent CLIs read the project's `AGENTS.md`, `CLAUDE.md` and config files. Click **Trust folder** in the Explorer or run `Workspace: Trust Folder`. Trusting a folder also trusts every folder inside it, and `Workspace: Stop Trusting Folder` turns it off again. Folders already in Open Recent or your last session stay trusted after this update. ([#202](https://github.com/JashanSingla/tavrynecode/pull/202))

**Hot exit**: unsaved tabs come back after you quit Tavryne Code or it crashes. Edits are backed up a second after you stop typing. On the next start each one reopens with your text, marked unsaved, even if the file changed on disk or was deleted. Save to keep the text, or use Revert File or close the tab to drop it. ([#200](https://github.com/JashanSingla/tavrynecode/pull/200))

**Local history**: before a save or an agent edit overwrites a file, Tavryne Code keeps the previous version (up to 30 per file, files up to 1 MB). Use **File: Open Local History** to compare a version with the file on disk, or **File: Restore From Local History** to put it back. ([#201](https://github.com/JashanSingla/tavrynecode/pull/201))

**Checked updates**: before installing an update, Tavryne Code checks the downloaded file against the SHA-256 that GitHub lists for that release file. If they don't match, the file is deleted and nothing is installed. ([#196](https://github.com/JashanSingla/tavrynecode/pull/196))

**Import settings from VS Code**: `Preferences: Import Settings from VS Code` in the command palette (or Settings > Editor > Import) copies your font, tab size, word wrap, line numbers, auto save, layout and color theme from VS Code, Cursor or VSCodium, whichever you saved last. It runs only when you ask, and settings Tavryne Code does not have are skipped. Extensions are not installed. ([#198](https://github.com/JashanSingla/tavrynecode/pull/198))

**Open VSX**: Settings > Editor > Extension store lets the Marketplace tab search and install from Open VSX instead of the Visual Studio Marketplace. The Visual Studio Marketplace stays the default. ([#197](https://github.com/JashanSingla/tavrynecode/pull/197))

**Nix and AppImage on Linux**: `nix run github:JashanSingla/tavrynecode` runs the prebuilt release, and `packaging/linux/appimage.sh` turns a release binary into an AppImage (releases do not ship one yet). Both run from a read-only place, so when a new build is out Tavryne Code offers a Download button that opens the release page instead of Restart. ([#199](https://github.com/JashanSingla/tavrynecode/pull/199))

**Liquid glass is off by default**: new installs start with solid panels, an opaque window and a still highlight in menus, tabs and lists. Turning Liquid glass on in Settings > Appearance brings back the translucent panels and the gliding highlight together. Settings you already saved keep their value. ([#195](https://github.com/JashanSingla/tavrynecode/pull/195))

**Source Control freeze fix**: refreshing Source Control no longer blocks the UI while it processes a workspace with a very large number of untracked files. A fully untracked folder now shows as one entry instead of listing every file inside it. ([#190](https://github.com/JashanSingla/tavrynecode/pull/190))

**Steadier theme tests**: the tests that change the theme (palette, fade and glass) no longer fail at random when they run in parallel. Nothing changes in the app itself. ([#192](https://github.com/JashanSingla/tavrynecode/pull/192))

**Translations**: the new Restricted Mode, local history, import, update and extension store texts are translated into French, Malay and Vietnamese. ([#203](https://github.com/JashanSingla/tavrynecode/pull/203))
@id
**Mode Terbatas untuk folder baru**: folder yang belum pernah kamu percayai dibuka dalam Mode Terbatas. Tavryne Code tidak menjalankan Git di folder itu (`core.fsmonitor` atau hook di repo bisa menjalankan kode begitu Git membacanya), tidak memakai Python dari `.venv`-nya, tidak menjalankan task proyek seperti script `npm run` atau `gradlew`, dan tidak menyalakan agent di sana, karena CLI agent membaca `AGENTS.md`, `CLAUDE.md`, dan file konfigurasi proyek. Klik **Percayai folder** di Explorer atau jalankan `Workspace: Percayai Folder`. Folder yang dipercaya ikut membuat semua folder di dalamnya dipercaya, dan `Workspace: Batal Percayai Folder` mematikannya lagi. Folder yang sudah ada di Open Recent atau sesi terakhir tetap dipercaya setelah update ini. ([#202](https://github.com/JashanSingla/tavrynecode/pull/202))

**Hot exit**: tab yang belum disimpan muncul lagi setelah Tavryne Code ditutup atau crash. Editan dicadangkan satu detik setelah kamu berhenti mengetik. Saat Tavryne Code dibuka lagi, tiap tab kembali dengan teksmu dan tetap bertanda belum disimpan, walaupun file-nya sudah berubah di disk atau dihapus. Simpan untuk memakai teks itu, atau pakai Kembalikan File atau tutup tab-nya untuk membuangnya. ([#200](https://github.com/JashanSingla/tavrynecode/pull/200))

**Riwayat lokal**: sebelum file ditimpa saat disimpan atau diedit agen, Tavryne Code menyimpan versi sebelumnya (maksimal 30 per file, untuk file sampai 1 MB). Pakai **File: Buka Riwayat Lokal** untuk membandingkan versi lama dengan file di disk, atau **File: Pulihkan dari Riwayat Lokal** untuk mengembalikannya. ([#201](https://github.com/JashanSingla/tavrynecode/pull/201))

**Update dicek dulu**: sebelum memasang update, Tavryne Code mencocokkan file unduhan dengan SHA-256 yang dicantumkan GitHub untuk file rilis itu. Kalau tidak cocok, file dihapus dan tidak ada yang dipasang. ([#196](https://github.com/JashanSingla/tavrynecode/pull/196))

**Impor pengaturan dari VS Code**: `Preferensi: Impor Pengaturan dari VS Code` di command palette (atau Pengaturan > Editor > Impor) menyalin font, ukuran tab, word wrap, nomor baris, auto save, tata letak, dan tema warna dari VS Code, Cursor, atau VSCodium, mana yang terakhir kamu simpan. Hanya jalan saat kamu minta, dan pengaturan yang tidak ada di Tavryne Code dilewati. Extension tidak ikut dipasang. ([#198](https://github.com/JashanSingla/tavrynecode/pull/198))

**Open VSX**: Settings > Editor > Toko ekstensi membuat tab Marketplace mencari dan memasang ekstensi dari Open VSX, bukan dari Visual Studio Marketplace. Visual Studio Marketplace tetap jadi bawaan. ([#197](https://github.com/JashanSingla/tavrynecode/pull/197))

**Nix dan AppImage untuk Linux**: `nix run github:JashanSingla/tavrynecode` menjalankan rilis prebuilt, dan `packaging/linux/appimage.sh` mengubah binary rilis jadi AppImage (rilis belum menyertakannya). Keduanya berjalan dari lokasi read-only, jadi saat ada build baru Tavryne Code menampilkan tombol Unduh yang membuka halaman rilis, bukan Mulai ulang. ([#199](https://github.com/JashanSingla/tavrynecode/pull/199))

**Liquid glass mati secara default**: instalasi baru mulai dengan panel solid, jendela tidak transparan, dan highlight diam di menu, tab, dan daftar. Menyalakan Liquid glass di Settings > Appearance mengembalikan panel tembus pandang dan highlight yang meluncur sekaligus. Setting yang sudah tersimpan tetap seperti sebelumnya. ([#195](https://github.com/JashanSingla/tavrynecode/pull/195))

**Perbaikan macet Source Control**: refresh Source Control tidak lagi menahan UI saat memproses workspace dengan sangat banyak file untracked. Folder yang seluruhnya untracked kini tampil sebagai satu entri, bukan daftar semua file di dalamnya. ([#190](https://github.com/JashanSingla/tavrynecode/pull/190))

**Test tema lebih stabil**: test yang mengubah tema (palet, transisi, dan glass) tidak lagi gagal acak saat dijalankan paralel. Tidak ada perubahan di aplikasinya. ([#192](https://github.com/JashanSingla/tavrynecode/pull/192))

**Terjemahan**: teks baru untuk Mode Terbatas, riwayat lokal, impor, update, dan toko ekstensi sudah diterjemahkan ke bahasa Prancis, Melayu, dan Vietnam. ([#203](https://github.com/JashanSingla/tavrynecode/pull/203))

@release 2026-12-09
@title en: Vietnamese UI localization, full agent polish, and instant diff jump
@title id: Lokalisasi UI bahasa Vietnam, perbaikan UI Full Agent, dan lompat diff instan
@en
**Linux terminal**: interactive terminal commands can now show password prompts and accept input without echo when the program requests it. ([#185](https://github.com/JashanSingla/tavrynecode/pull/185))

Line numbers stay readable when you scroll sideways with a wallpaper or a transparent theme. The gutter uses the editor's background color and fades into the code at its right edge.

Fullscreen agent chat hides the file explorer and puts chat history on the left. The message box uses a solid background, and the Antigravity header shows the Google logo and account count. Account details are in Agent settings. If a provider goes silent after idle, Tavryne Code retries once and shows a reconnect error if the new session stays silent. ([#173](https://github.com/JashanSingla/tavrynecode/pull/173))

**Vietnamese UI localization**: added a Vietnamese (`Tiếng Việt`) interface translation covering 2,184 UI strings across menus, settings, panels, and messages, with automatic Windows and POSIX locale detection and a `Tiếng Việt` option in Settings > Language ([#172](https://github.com/JashanSingla/tavrynecode/pull/172)). Also synced `i18n/source.tsv` with the French and Malay packs.

**Full agent polish & instant diff jump**: removed the 40-frame line-by-line edit replay loop so edits apply once and jump straight to the first changed line, moved agent diff preparation off the UI thread with automatic jump to the first hunk, unified full-agent header width checks to stop duplicate account pills and truncated agent names (`Go...`), removed the left vertical bar on active chat cards, and moved chat row hover buttons into a hover-only overlay so chat metadata gets full width ([#171](https://github.com/JashanSingla/tavrynecode/pull/171)).

**Live File Explorer**: new, renamed, and deleted files and folders appear automatically without pressing Refresh. ([#186](https://github.com/JashanSingla/tavrynecode/pull/186))

**Linux terminal prompt**: the cursor stays on the prompt line in interactive shells like `sudo su`, the stray `\` before the root prompt is gone, `ls` columns line up, and progress bars that redraw with `\r` show only their last state. ([#188](https://github.com/JashanSingla/tavrynecode/pull/188))
@id
**Terminal Linux**: perintah interaktif kini bisa menampilkan prompt kata sandi dan menerima input tanpa menampilkannya saat program meminta. ([#185](https://github.com/JashanSingla/tavrynecode/pull/185))

Nomor baris tetap terbaca saat editor digeser ke samping dengan wallpaper atau tema transparan. Latar nomor baris mengikuti warna editor dan memudar ke arah kode di sisi kanan.

Mode chat agen layar penuh menyembunyikan penjelajah file dan menampilkan riwayat chat di kiri. Kolom pesan memakai latar solid, dan header Antigravity menampilkan logo Google serta jumlah akun. Detail akun tersedia di pengaturan Agen. Jika provider diam setelah idle, Tavryne Code mencoba lagi sekali dan menampilkan pesan untuk menyambung ulang jika sesi baru juga diam. ([#173](https://github.com/JashanSingla/tavrynecode/pull/173))

**Lokalisasi UI bahasa Vietnam**: menambahkan terjemahan antarmuka bahasa Vietnam (`Tiếng Việt`) yang mencakup 2.184 string UI di menu, pengaturan, panel, dan pesan, lengkap dengan deteksi bahasa sistem otomatis di Windows dan POSIX serta pilihan `Tiếng Việt` di Settings > Language ([#172](https://github.com/JashanSingla/tavrynecode/pull/172)). Turut menyinkronkan `i18n/source.tsv` dengan paket bahasa Prancis dan Melayu.

**Perbaikan UI Full Agent & lompat diff instan**: menghapus animasi replay edit 40 frame per baris agar perubahan diterapkan sekali dan langsung melompat ke baris yang berubah, memindahkan persiapan diff agent ke luar UI thread dengan lompat otomatis ke hunk pertama, menyatukan perhitungan lebar header Full Agent agar pill akun tidak muncul ganda atau memotong nama agent (`Go...`), menghapus garis vertikal di sisi kiri kartu chat aktif, dan memindahkan tombol hover chat ke overlay agar teks tidak terpotong ([#171](https://github.com/JashanSingla/tavrynecode/pull/171)).

**Penjelajah file realtime**: file dan folder yang dibuat, diganti namanya, atau dihapus langsung diperbarui tanpa menekan Refresh. ([#186](https://github.com/JashanSingla/tavrynecode/pull/186))

**Prompt terminal Linux**: kursor tetap di baris prompt pada shell interaktif seperti `sudo su`, `\` nyasar sebelum prompt root sudah hilang, kolom `ls` rata, dan progress bar yang digambar ulang dengan `\r` hanya menampilkan kondisi terakhirnya. ([#188](https://github.com/JashanSingla/tavrynecode/pull/188))

@release 2026-12-07
@title en: Compact assistant UI, Free Plan label, working Google Flow, Screentone wallpaper, and menubar hover fix
@title id: UI assistant lebih ringkas, label Free Plan, Google Flow siap pakai, wallpaper Screentone, dan perbaikan hover menubar
@en
**Menubar hover fix**: fixed the top menubar liquid hover pill getting stuck or flickering when moving the cursor off `File`/`Edit`/`Selection` triggers by moving occlusion to the strip container, pinning the strip height, and clearing hover cleanly on pointer leave.

**Pre-release distribution & legacy upgrade bridge**: legacy `BuildDev-*` installs now receive an automatic upgrade notification directly to the newest `v0.0.1-pre.x` pre-release via a dedicated migration bridge release, and the website automatically resolves and downloads the highest SemVer pre-release for your platform.

**Compact assistant UI & Free Plan**: split Antigravity/OpenCode account cards into two rows so badges no longer collide with action buttons or crush emails to `...`, normalized starter/free tiers (such as `Antigravity Starter Quota`) to **Free Plan**, and gave the sidebar profile pill full width.

**Working Google Flow & Screentone wallpaper**: replaced the non-working default-browser Flow slot with real `gflow auth login` (`auto`/`chrome`/`internal`) and `gflow auth status` against `flow.google.com`, fixed `gflow_run` flags and MCP server naming (`tavrynecode-gflow`), and switched the wallpaper gallery to light/dark Screentone presets.
@id
**Perbaikan hover menubar atas**: memperbaiki pill hover menubar yang nyangkut atau berkedip saat kursor keluar dari tombol menu (`File`/`Edit`/`Selection`) dengan memindahkan `occlude` ke container strip, mengunci tinggi strip, dan membersihkan state hover saat pointer keluar.

**Distribusi pre-release & jembatan upgrade build lama**: instalasi `BuildDev-*` lama sekarang langsung mendapat notifikasi update ke pre-release `v0.0.1-pre.x` terbaru lewat rilis jembatan migrasi, dan website otomatis memilih serta mengunduh installer pre-release SemVer terbaru untuk sistem kamu.

**UI assistant ringkas & Free Plan**: memecah kartu akun Antigravity/OpenCode menjadi 2 baris agar badge tidak menabrak tombol aksi atau memotong email jadi `...`, menormalisasi tier starter/free (`Antigravity Starter Quota`) menjadi **Free Plan**, serta memberi lebar penuh pada pill profil di sidebar.

**Google Flow aktif penuh & wallpaper Screentone**: mengganti mode login browser default yang tidak fungsional dengan `gflow auth login` (`auto`/`chrome`/`internal`) dan `gflow auth status` asli ke `flow.google.com`, memperbaiki flag `gflow_run` serta penamaan MCP (`tavrynecode-gflow`), dan mengganti galeri wallpaper ke preset Screentone terang/gelap.

@release 2026-12-06
@title en: First pre-release (v0.0.1-pre.1), reliable in-app changelog, visual ACP settings, and workspace layout controls
@title id: Pre-release pertama (v0.0.1-pre.1), changelog dalam aplikasi yang selalu tampil, form pengaturan ACP, dan kontrol tata letak workspace
@en
**Pre-release `v0.0.1-pre.1` & cleaner title bar**: Tavryne Code moves from `BuildDev-*` development snapshots to versioned pre-release builds starting at `v0.0.1-pre.1`. The static `DEV` badge in the title bar is replaced with the running release version (`v0.0.1-pre.1`), which opens the changelog when clicked. The built-in updater compares both SemVer pre-release tags (`v*`) and legacy `BuildDev-*` tags so older installs upgrade cleanly.

**Reliable changelog system**: fixed three bugs that caused What's New to open empty after an update or before downloading one. The `changelog.flux` parser no longer merges entries if an `@release` header is missing (and fixed three earlier entries from 2026-11-15), What's New now falls back to GitHub release notes before updating and embedded git commit history after updating whenever `changelog.flux` has no newer prose entry, and a **Show all releases** button lets you view the full history in one click. Pull requests touching application code now also check that `changelog.flux` is updated.

**Visual ACP settings & agent reliability**: edit ACP agent settings in a visual form instead of raw JSON ([#167](https://github.com/JashanSingla/tavrynecode/pull/167)), auto-heal failing MCP servers on startup and prompt retry, and fix OpenCode/ACP cold-start and idle stalls with API key authentication support.

**Appearance, Git gutter, & platform polish**: added toggles for **Compact mode**, **Show activity bar**, **Show status bar**, **Show breadcrumbs**, **Show tab close button**, **Sidebar on the right**, and **Editor line height** ([#156](https://github.com/JashanSingla/tavrynecode/pull/156)-[#161](https://github.com/JashanSingla/tavrynecode/pull/161)). Source Control now renders an index-to-buffer gutter with inline hunk preview ([#164](https://github.com/JashanSingla/tavrynecode/pull/164)) and prepares diff rows and commit graphs off the UI thread ([#163](https://github.com/JashanSingla/tavrynecode/pull/163)). Also added auto-reload for externally modified clean files, VS Code-style terminal shell profiles and scrollable tabs, hardened WebView2/VS Code extension hosting, and macOS Open With, native menus, and `Cmd` shortcut sync.
@id
**Pre-release `v0.0.1-pre.1` & title bar lebih bersih**: Tavryne Code beralih dari build pengembangan `BuildDev-*` ke rilis pre-release berversi mulai dari `v0.0.1-pre.1`. Badge `DEV` di title bar dihapus dan diganti dengan versi rilis aktif (`v0.0.1-pre.1`) yang bisa diklik untuk langsung membuka changelog. Updater bawaan mendukung perbandingan tag SemVer pre-release (`v*`) maupun `BuildDev-*` lama agar instalasi lama tetap bisa naik versi dengan rapi.

**Sistem changelog yang selalu tampil**: memperbaiki tiga bug yang membuat halaman Yang Baru kadang kosong setelah update atau saat melihat catatan update. Parser `changelog.flux` kini tidak menimpa entri bila header `@release` terlewat (serta memperbaiki tiga entri 2026-11-15 yang tergabung), halaman Yang Baru memakai fallback catatan rilis GitHub sebelum update dan daftar commit bawaan setelah update bila `changelog.flux` belum punya entri baru, serta tersedia tombol **Tampilkan semua rilis** untuk melihat seluruh riwayat dalam satu klik. Pull request yang mengubah kode aplikasi kini juga dicek agar menyertakan pembaruan `changelog.flux`.

**Form pengaturan ACP visual & keandalan agent**: ubah konfigurasi agent ACP lewat form visual tanpa edit JSON mentah ([#167](https://github.com/JashanSingla/tavrynecode/pull/167)), auto-heal server MCP yang gagal saat startup dan retry prompt, serta perbaikan cold-start/stagnasi OpenCode/ACP dan dukungan autentikasi API key.

**Tampilan, gutter Git, & penyempurnaan platform**: tambahan toggle **Mode ringkas**, **Tampilkan activity bar**, **Tampilkan status bar**, **Tampilkan breadcrumbs**, **Tampilkan tombol tutup tab**, **Sidebar di kanan**, serta pengaturan **Tinggi baris editor** ([#156](https://github.com/JashanSingla/tavrynecode/pull/156)-[#161](https://github.com/JashanSingla/tavrynecode/pull/161)). Source Control kini menampilkan gutter perubahan terhadap index beserta pratinjau hunk inline ([#164](https://github.com/JashanSingla/tavrynecode/pull/164)) dan menyiapkan baris diff serta grafik commit di luar thread UI ([#163](https://github.com/JashanSingla/tavrynecode/pull/163)). Turut hadir muat ulang otomatis untuk file bersih yang berubah di disk, profil shell terminal & tab yang bisa digulir, perbaikan host ekstensi WebView2/VS Code, serta Open With, menu native, dan sinkronisasi pintasan `Cmd` di macOS.

@release 2026-11-25
@title en: A WSL folder no longer freezes the window at startup
@title id: Folder WSL tidak lagi membekukan jendela saat mulai
@en
With **Read WSL folders through a helper in the distro** on, the first launch after an update installed the helper on the window's own thread: the window stopped responding until the ~13 MB download finished, and a slow connection could keep it there for minutes. Tavryne Code now opens immediately, moving WSL session restore, file saves, and per-distro helper installation off the UI thread. Downloads and helper RPCs enforce timeouts (evicting wedged helpers automatically), failed installs back off per distro instead of retrying on every call, and toggling the setting warms or drops the helper without stalling the window.
@id
Dengan **Baca folder WSL lewat helper di dalam distro** aktif, peluncuran pertama setelah pembaruan memasang helper di thread jendela: jendela berhenti merespons sampai unduhan ~13 MB selesai, dan koneksi lambat bisa menahannya bermenit-menit. Sekarang Tavryne Code langsung terbuka dengan memindahkan pemulihan sesi WSL, penyimpanan file, serta pemasangan helper per distro ke latar belakang. Unduhan dan RPC helper kini memiliki batas waktu (otomatis melepas helper yang macet), kegagalan pasang menerapkan jeda per distro, dan mengubah pengaturannya langsung menghangatkan atau melepas helper tanpa membekukan jendela.

@release 2026-11-25
@title en: WizTree AI & Disk Analyzer, Smart Agent Queue, Interactive Tables, Editable Bedrock NBT, Multi-Terminal, and Native UI Precision
@title id: WizTree AI & Penganalisis Disk, Queue Agent Cerdas, Tabel Interaktif, Edit NBT Bedrock, Multi-Terminal, dan Presisi UI Native
@en
**Built-in Rust WizTree & Zero-Overhead AI Disk Context**: Tavryne Code ships a pure-Rust **WizTree disk usage analyzer** (`Ctrl+Shift+Y` or the drive icon in the Activity Bar) with a bounded parallel flat-arena indexer, interactive squarified treemap, expandable size-sorted tree, extension breakdown, top 100 largest files, synchronized tree/treemap hover, directional view transitions, aligned columns, and an animated **WizTree Settings (`⚙`)** popover (treemap toggle, hidden files, skip build caches, sorting, minimum size filter, treemap height). WizTree feeds a single-pass compact disk map (largest/smallest folders, cache/waste hotspots, extensions, and top files) directly to AI agents via `@wiztree`, **Ask Agent**, automatic disk-intent detection, workspace context, or `tavrynecode --wiztree`. Fixed prompt context extraction so `@wiztree`, `@file`, terminal output, and error blocks are always read from the actual sent message instead of the cleared composer input, letting AI agents answer disk queries in **0-1 tool calls** instead of running multi-step shell scripts.

**Rebuilt Agent Queue, Context-Aware Force Send, & Interactive Markdown Tables**: queued prompts now execute one-by-one in strict FIFO order with a full Queue panel (**Pause / Resume**, **Clear**, and per-item **Send Now**, **Move Up / Down**, **Edit**, and **Remove**). Pressing **Ctrl+Enter** or **Now** while the agent is busy snapshots the active task's progress (original prompt, plan, tools, edited files, and partial output), interrupts cleanly, handles the urgent request first, and resumes the paused task until complete (skipping continuation when already finished). Agent replies now render Markdown tables with a **responsive, interactive native table widget**: non-wrapping right-aligned numeric/byte-size columns, generous scrollable path/text columns with automatic horizontal scroll on narrow panels, click-header smart sorting (byte sizes, percentages, numbers, and text with pinned `Total` rows), click-cell to open workspace files or copy values, and one-click **Copy Markdown** / **Copy CSV**. Fixed the startup `Invalid params: effort not found: medium` error on non-reasoning models by deferring `thought_level` until a saved model switch updates valid choices and silencing background startup option mismatches.

**Isolated Background Agent Lifecycle, Live Physics/Math Resource Optimizer, & Safe Runtime Auto-Install**: every AI agent runs inside an isolated Windows process group and **Job Object** (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, created suspended before assignment plus recursive process-tree cleanup on shutdown) while keeping full access to your laptop's `PATH`, SDKs, and workspace. Closing Tavryne Code while an agent is actively running hides the window to the **Windows System Tray** (with status/completion alerts, `Open Tavryne Code`, `Stop AI Agent & Exit`, and single-instance wake on relaunch); closing once agents are stopped shuts down Tavryne Code and terminates every agent process tree (including Bun/OpenCode child servers) with zero zombie processes. Idle auto-disable is now **off by default**: instead of killing your agent after 10 minutes, Tavryne Code runs a non-destructive **Newton's Law of Cooling + critically damped harmonic oscillator** memory trimmer and Windows **EcoQoS** controller across the live Job Object (dropping idle OpenCode 2 RAM by up to ~94% with ~25 ms wake latency), pairs it with **Shannon delta context deduplication**, **Gibbs-Boltzmann water-filling** context budgeting, lean lossless OpenCode 2 runtime flags, zero-copy pipe reads, `O(N)` JSON-RPC framing, and UI event coalescing while keeping every ACP tool, search, and model feature 100% live. Agent runtime setup also fixes the Windows registry `Path` NUL-byte bug (`npm could not start`) and automatically installs **SHA-256-verified** Node.js/npm or `uv` atomically into `~/.tavrynecode/runtime/`.

**Full Editable Minecraft Bedrock Data & Multi-Language Multi-Terminal**: binary Minecraft Bedrock files (`level.dat`, `level.dat_old` old and modern formats, `.mcstructure`, `.nbt`, plus Java NBT) now open as clean editable SNBT with live syntax diagnostics and lossless binary saving, alongside read-only **LevelDB** (`db/*.log`, `db/*.ldb` with Snappy/Zlib decompression) inspection and Bedrock pack/world context. The terminal panel now supports **multiple terminal tabs** (`+` or `Ctrl+Shift+\``) with independent working directory, output, scroll, draft command, and exit routing per tab; parses errors and stack traces across Python, JS/TS (`tsc`), Rust, Go, Java, Kotlin, C/C++, C#/.NET, Zig, PHP, Ruby, Lua, Dart, Swift, Shell, and PowerShell with one-click `file:line:col` editor jump links; and fixes the empty-prompt `Tab` directory-spam bug with inline completion cycling.

**Precision Native UI, Navigation, & Editor Ergonomics**: tightened oversized rounded radii (`8-14 px` / pills) across the Agent panel and glass overlays to crisp `2-6 px` native geometry; removed the redundant assistant speaker label above `Worked`; aligned the activity timeline circles and 1 px connector rails to exact odd-pixel centers; fixed the Windows frameless window top border offset so the top of the title bar is never clipped above the screen and centered the `Run` / `Minimize` / `Maximize` / `Close` title bar icons precisely. Added **Explorer pixel-accurate hover tracking** at any scroll depth, global **Mouse Back/Forward** (`Alt+Left`/`Alt+Right` + Title Bar & WizTree `←`/`→` buttons), **Settings > Editor > Wheel scroll speed** (`50%` to `300%`, [#112](https://github.com/JashanSingla/tavrynecode/issues/112)), narrow-width responsive fixes, live hover-preview theme dropdown, smooth gliding toggles, smooth Agent file chip jump, and auto-scrolling tab bar. Completely removed discontinued Live Share (`src/collab/`, `relay/`, and 4 unused crates) and Mura ACP entries.
@id
**WizTree Rust Bawaan & Konteks Disk AI Tanpa Beban**: Tavryne Code kini membawa **penganalisis penggunaan disk WizTree** berbasis Rust murni (`Ctrl+Shift+Y` atau ikon drive di Activity Bar) dengan indekser paralel flat-arena yang hemat memori, treemap interaktif, pohon folder terurut ukuran, rincian ekstensi, daftar 100 file terbesar, sinkronisasi hover pohon/treemap, transisi terarah, kolom tabel sejajar, serta popover **Pengaturan WizTree (`⚙`)** beranimasi (toggle treemap, file tersembunyi, lewati cache build, urutan, filter ukuran minimum, tinggi treemap). WizTree menyuplai peta disk ringkas satu-pass (folder terbesar/terkecil, titik boros/cache, ekstensi, dan file terbesar) langsung ke AI agent lewat `@wiztree`, **Tanya Agent**, deteksi otomatis pertanyaan disk, konteks workspace, atau `tavrynecode --wiztree`. Bug pembacaan konteks saat pesan dikirim telah diperbaiki sehingga `@wiztree`, `@file`, output terminal, dan error selalu dibaca dari teks pesan yang dikirim (bukan kotak input yang sudah dikosongkan), membuat AI agent menjawab analisis disk dalam **0-1 tool call** tanpa skrip shell berulang.

**Sistem Queue Agent Baru, Force Send Ber-konteks, & Tabel Markdown Interaktif**: antrean pesan kini dijalankan satu per satu secara berurutan (FIFO) dengan panel Queue lengkap (**Jeda / Lanjut**, **Hapus semua**, serta per-item **Kirim Sekarang**, **Naikkan / Turunkan**, **Edit**, dan **Hapus**). Menekan **Ctrl+Enter** atau **Sekarang** saat agent sibuk merekam progres tugas aktif (prompt awal, plan, tool, file diubah, dan output terakhir), membatalkan giliran secara rapi, mengerjakan pesan prioritas lebih dulu, lalu otomatis melanjutkan tugas sebelumnya sampai tuntas (dan melewati kelanjutan bila sudah selesai). Balasan agent kini merender tabel Markdown dengan **widget tabel native yang responsif dan interaktif**: kolom angka/ukuran rata kanan tanpa patah baris, kolom teks/path lega dengan scroll horizontal otomatis di panel sempit, klik header untuk urutkan cerdas (ukuran byte, persen, angka, dan teks dengan baris `Total` tetap di bawah), klik sel untuk langsung buka file workspace atau salin nilai, serta tombol satu klik **Salin Markdown** dan **Salin CSV**. Error startup `Invalid params: effort not found: medium` pada model non-reasoning diperbaiki dengan menunggu opsi model baru selesai dimuat sebelum menyetel `thought_level` dan membisukan mismatch opsi otomatis saat startup.

**Lifecycle Agent Terisolasi, Optimasi Fisika/Matematika Live, & Pasang Runtime Otomatis**: setiap AI agent berjalan dalam process group dan **Windows Job Object** tersendiri (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, dibuat suspended sebelum ditempel ditambah sapuan pohon proses rekursif saat keluar) sambil tetap mendeteksi `PATH`, SDK, dan workspace laptop. Menutup Tavryne Code saat agent masih berjalan menyembunyikan jendela ke **Windows System Tray** (dengan notifikasi status/selesai, `Buka Tavryne Code`, `Hentikan AI Agent & Keluar`, dan bangun otomatis saat `tavrynecode.exe` dibuka ulang); menutup setelah agent berhenti langsung mematikan penuh sistem dan seluruh proses anak agent (termasuk proses Bun/OpenCode) tanpa proses zombie. Fitur auto-disable saat diam kini **mati secara bawaan**: alih-alih mematikan agent setelah 10 menit, Tavryne Code menjalankan pendingin memori non-destruktif berbasis **Hukum Pendinginan Newton + osilator harmonik teredam kritis** serta **Windows EcoQoS** pada Job Object yang tetap hidup (memangkas RAM diam OpenCode 2 hingga ~94% dengan waktu bangun ~25 ms), dipadukan dengan **deduplikasi konteks delta Shannon**, alokasi anggaran konteks **Gibbs-Boltzmann water-filling**, flag runtime OpenCode 2 yang ringan tanpa mengurangi fitur, pembacaan pipe zero-copy, framing JSON-RPC `O(N)`, dan penggabungan event UI agar seluruh tool, search, dan model ACP tetap 100% aktif. Pemasangan environment agent juga memperbaiki bug NUL-byte registry `Path` Windows (`npm could not start`) dan otomatis mengunduh serta memasang runtime resmi **Node.js/npm** atau **uv** berverifikasi **SHA-256** secara atomik di `~/.tavrynecode/runtime/`.

**Dukungan Penuh Edit Data Minecraft Bedrock & Multi-Terminal Multibahasa**: file biner Minecraft Bedrock (`level.dat`, `level.dat_old` format lama maupun baru, `.mcstructure`, `.nbt`, serta NBT Java) kini terbuka sebagai SNBT bersih yang bisa diedit dengan diagnostik langsung dan disimpan kembali ke biner secara lossless, dilengkapi viewer baca-saja **LevelDB** (`db/*.log`, `db/*.ldb` dengan dekompresi Snappy/Zlib) serta konteks dunia/pack Bedrock. Panel terminal kini mendukung **banyak tab terminal** (`+` atau `Ctrl+Shift+\``) dengan direktori kerja, output, scroll, draf perintah, dan routing exit masing-masing; memahami error dan stack trace lintas Python, JS/TS (`tsc`), Rust, Go, Java, Kotlin, C/C++, C#/.NET, Zig, PHP, Ruby, Lua, Dart, Swift, Shell, dan PowerShell dengan klik langsung ke `file:baris:kolom`; serta memperbaiki bug tombol `Tab` kosong dengan cycling kandidat inline.

**Presisi UI Native, Navigasi, & Ergonomi Editor**: sudut membulat berlebihan (`8-14 px` / pill) di panel Agent dan glass overlay dirapikan menjadi geometri native tajam `2-6 px`; label pembicara agent berulang di atas `Worked` dihapus; lingkaran dan garis vertikal `1 px` timeline aktivitas diratakan persis ke tengah piksel ganjil; offset bingkai atas jendela Windows diperbaiki agar bagian atas title bar tidak pernah terpotong ke atas layar sekaligus menyejajarkan ikon `Run` / `Minimize` / `Maximize` / `Close` tepat di tengah. Ditambahkan **sorotan hover Explorer presisi** di semua posisi scroll, navigasi global **tombol samping Mouse Back/Forward** (`Alt+Left`/`Alt+Right` + tombol `←`/`→` di Title Bar & WizTree), **Pengaturan > Editor > Kecepatan gulir roda** (`50%` sampai `300%`, [#112](https://github.com/JashanSingla/tavrynecode/issues/112)), perbaikan tata letak panel sempit, dropdown tema pratinjau langsung saat hover, switch meluncur halus, lompat halus dari chip file Agent, dan tab bar auto-scroll. Fitur Live Share (`src/collab/`, `relay/`, dan 4 crate tak terpakai) serta pilihan agent Mura ACP telah dihapus sepenuhnya.

@release 2026-11-21
@title en: Saving in a WSL folder no longer hangs
@title id: Menyimpan di folder WSL tidak macet lagi
@en
Saving a file through the WSL helper hung the editor: the helper answers a write with one JSON frame, and Tavryne Code waited for a second frame that a write never sends, so the save never came back and the window stopped responding instead of falling back to the shared folder. A write now reads only the answer it gets and returns. A test with a mock helper keeps it that way without needing a WSL distro.
@id
Menyimpan file lewat helper WSL membuat editor macet: helper menjawab penulisan dengan satu frame JSON, sementara Tavryne Code menunggu frame kedua yang tidak pernah dikirim untuk penulisan, jadi penyimpanan tidak pernah kembali dan jendela berhenti merespons alih-alih beralih ke folder bersama. Sekarang penulisan hanya membaca jawaban yang dikirim lalu selesai. Tes dengan helper tiruan menjaganya tetap begitu tanpa perlu distro WSL.

@release 2026-11-19
@title en: Unmatched brackets underlined as you type
@title id: Kurung tanpa pasangan digarisbawahi saat mengetik
@en
A bracket that has no partner now gets a red underline a moment after you stop typing, so an extra `}` or a missing `)` shows up before you run anything ([#105](https://github.com/JashanSingla/tavrynecode/issues/105)). Hover it to read what is wrong: unmatched, not closed, or closing the wrong kind. It works in Python, Rust, JavaScript, TypeScript, C, C++, C#, Java, Kotlin, Go, Swift, Dart, PHP, JSON and CSS, and skips brackets inside strings and comments. Tavryne Code checks the brackets only, not the rest of the syntax, and adds nothing to its size for it.
@id
Kurung yang tidak punya pasangan sekarang diberi garis bawah merah sesaat setelah kamu berhenti mengetik, jadi `}` yang kelebihan atau `)` yang kurang langsung kelihatan sebelum kamu menjalankan apa pun ([#105](https://github.com/JashanSingla/tavrynecode/issues/105)). Arahkan kursor ke garisnya untuk membaca masalahnya: tanpa pasangan, belum ditutup, atau menutup jenis kurung yang salah. Fitur ini jalan di Python, Rust, JavaScript, TypeScript, C, C++, C#, Java, Kotlin, Go, Swift, Dart, PHP, JSON, dan CSS, dan melewati kurung di dalam string dan komentar. Tavryne Code hanya memeriksa kurungnya, bukan seluruh sintaks, dan ukurannya tidak bertambah karenanya.

@release 2026-11-18
@title en: Agents you already have, found
@title id: Agent yang sudah ada, langsung ketemu
@en
Tavryne Code now finds the agents already on your PC the way Windows does: on the PATH as Windows has it right now (an agent installed while Tavryne Code is open shows up the next time you open the agent list) and in the folders installers use, such as npm, pnpm, bun, Scoop, WinGet and `~/.local/bin`. **OpenCode 2** installed with npm is used as it is, without a second download, and a download button for an agent that is already there just switches to it. When **Claude Code** or **Codex** is installed, the list says so: only their small ACP bridge is added. The agent list also fits a narrow panel now: the maker's name goes first, the badges shrink to a star, and nothing runs into the state or the download button.
@id
Tavryne Code sekarang menemukan agent yang sudah ada di PC kamu seperti cara Windows mencarinya: dari PATH Windows saat itu juga (agent yang dipasang saat Tavryne Code terbuka muncul begitu daftar agent dibuka lagi) dan dari folder yang dipakai installer, seperti npm, pnpm, bun, Scoop, WinGet dan `~/.local/bin`. **OpenCode 2** yang dipasang lewat npm langsung dipakai, tanpa diunduh lagi, dan tombol unduh untuk agent yang ternyata sudah ada cukup beralih ke agent itu. Kalau **Claude Code** atau **Codex** sudah terpasang, daftar memberitahunya: tinggal jembatan ACP-nya yang kecil yang ditambahkan. Daftar agent juga pas di panel sempit: nama pembuat disembunyikan dulu, badge mengecil jadi bintang, dan tidak ada lagi yang menabrak status atau tombol unduh.

@release 2026-11-18
@title en: Twelve live backgrounds, and TavryneSky
@title id: Dua belas latar hidup, dan TavryneSky
@en
The animated backgrounds are new: **twelve scenes drawn live** instead of pixel videos. Clouds at dusk, a moonlit ocean, mountains in fog, the northern lights, a pine forest with fireflies, a lake, a beach at sunset, dunes, a city with its windows going on and off, rain, snow and a galaxy. They take their colors from your theme, so changing the theme recolors the scene at once (light themes turn it to day), they fit any window size, and nothing is downloaded or decoded. Settings > Appearance shows each one as a live preview in your theme. **Background animation is now off by default**: the scene stands still and costs no CPU. Turned on, the scene moves (about 10 to 15% of one CPU core while Tavryne Code is in front), and Tavryne Code first measures what your PC can take and tells you whether it is light, fine or heavy there. The new **TavryneSky** theme (violet night with a peach accent, from the website's dusk) brings the clouds with it, and the background you had comes back when you pick another theme. Changing theme now fades smoothly from the old colors to the new ones.
@id
Latar beranimasi sekarang baru: **dua belas scene yang digambar langsung**, bukan video piksel lagi. Awan senja, laut di bawah bulan, pegunungan berkabut, aurora, hutan pinus dengan kunang-kunang, danau, pantai saat matahari terbenam, bukit pasir, kota dengan jendela yang menyala dan padam, hujan, salju, dan galaksi. Warnanya diambil dari tema kamu, jadi ganti tema langsung mewarnai ulang scene-nya (tema terang mengubahnya jadi siang), pas di ukuran jendela apa pun, dan tidak ada yang diunduh atau di-decode. Pengaturan > Tampilan menampilkan masing-masing sebagai pratinjau hidup dalam tema kamu. **Animasi latar sekarang mati secara default**: scene-nya diam dan tidak memakai CPU. Kalau dinyalakan, scene bergerak (sekitar 10 sampai 15% dari satu core CPU saat Tavryne Code di depan), dan Tavryne Code lebih dulu mengukur apakah PC kamu sanggup, lalu memberi tahu apakah ringan, cukup, atau berat di PC itu. Tema baru **TavryneSky** (ungu malam dengan aksen persik, dari senja di website) membawa awannya sendiri, dan latar yang kamu pakai sebelumnya kembali saat memilih tema lain. Ganti tema sekarang berpindah warna dengan halus, bukan melompat.

@release 2026-11-16
@title en: Open with Tavryne Code
@title id: Buka dengan Tavryne Code
@en
Files open from **Windows Explorer** now: right-click a file or folder and pick **Open with Tavryne Code**, or double-click a code file. The installer has this as an option (on by default) and **Settings > Windows** turns it on and off. It adds Tavryne Code to Open with for .js, .ts, .json, .html, .css, .py and other code and text files; types no app opens yet open in Tavryne Code right away, and for the rest Windows lets you pick Tavryne Code once and tick Always. A file opened this way joins the Tavryne Code window that is already open instead of starting a second one, and a fresh start opens it on top of your last session.
@id
File sekarang bisa dibuka dari **Windows Explorer**: klik kanan file atau folder lalu pilih **Open with Tavryne Code**, atau klik ganda file kode. Installer menyediakannya sebagai opsi (aktif secara default) dan **Pengaturan > Windows** bisa menyalakan atau mematikannya. Tavryne Code ditambahkan ke Open with untuk file .js, .ts, .json, .html, .css, .py, dan file kode atau teks lainnya; jenis file yang belum punya aplikasi langsung terbuka di Tavryne Code, dan untuk yang lain Windows membiarkanmu memilih Tavryne Code sekali lalu mencentang Always. File yang dibuka begini masuk ke jendela Tavryne Code yang sudah terbuka, bukan membuka jendela kedua, dan kalau Tavryne Code belum jalan, file itu dibuka di atas sesi terakhirmu.

@release 2026-11-16
@title en: VS Code themes in Tavryne Code
@title id: Tema VS Code di Tavryne Code
@en
A color theme you install from the VS Code Marketplace, such as **Dracula** or **One Dark Pro**, now shows up in the theme menu in the status bar and in Settings, and recolors the interface and the code. Text that would be hard to read on the theme's surfaces is lifted to a readable contrast. File types an extension adds (like `.svelte`) open as its language, and the extension's page lists what Tavryne Code applied, with buttons to switch to its themes.
@id
Tema warna yang kamu pasang dari Marketplace VS Code, misalnya **Dracula** atau **One Dark Pro**, sekarang muncul di menu tema di bilah status dan di Pengaturan, lalu mewarnai antarmuka dan kode. Teks yang sulit dibaca di permukaan tema dinaikkan kontrasnya supaya tetap terbaca. Jenis file yang ditambahkan ekstensi (seperti `.svelte`) dibuka sebagai bahasanya, dan halaman ekstensi menampilkan apa saja yang dipakai Tavryne Code, dengan tombol untuk beralih ke temanya.

@release 2026-11-16
@title en: Command Code, over ACP
@title id: Command Code, lewat ACP
@en
The agent panel now lists **Command Code**, the coding agent for open models. Tavryne Code doesn't download it: install it once with `npm i -g command-code`, run `cmd login` in a terminal, and Tavryne Code finds it on PATH and starts it over the Agent Client Protocol when you pick it. Its logo ships with the app, so the panel shows the mark even though the registry lists no icon.
@id
Panel agent sekarang menampilkan **Command Code**, coding agent untuk model terbuka. Tavryne Code tidak mengunduhnya: pasang sekali dengan `npm i -g command-code`, jalankan `cmd login` di terminal, dan Tavryne Code menemukannya di PATH lalu menjalankannya lewat Agent Client Protocol saat kamu memilihnya. Logo-nya dibawa bareng aplikasi, jadi panel menampilkan mark-nya meskipun registry tidak menyediakan ikonnya.

@release 2026-11-15
@title en: One-click Copilot setup
@title id: Setup Copilot satu klik
@en
Setting up the built-in **Copilot ghost text** no longer needs a terminal:
when the language server is missing, Settings shows an **Install server**
button that installs it in the background (a **Get Node.js** button opens the
download page when Node.js itself is missing). While suggestions cannot work
yet, the status bar shows a small **Copilot** chip that says what is missing
and opens Settings on click; it disappears once suggestions are ready.
@id
Menyiapkan **ghost text Copilot** bawaan tidak lagi butuh terminal: kalau
language server-nya belum ada, Settings menampilkan tombol **Pasang server**
yang memasangnya di latar belakang (tombol **Unduh Node.js** membuka halaman
unduhan kalau Node.js-nya sendiri belum ada). Selama saran belum bisa jalan,
status bar menampilkan chip **Copilot** kecil yang menyebutkan apa yang
kurang dan membuka Settings saat diklik; chip itu hilang sendiri setelah
saran siap.

@release 2026-11-15
@title en: HTML preview says it runs a WebView
@title id: Pratinjau HTML bilang ia menjalankan WebView
@en
Opening the HTML preview now shows a notice first: the preview runs a WebView (WebView2), not Tavryne Code's native Rust UI. The preview only starts after you press Continue; Cancel opens nothing. A "Do not show again" box keeps the notice off from then on.
@id
Membuka pratinjau HTML sekarang menampilkan pemberitahuan dulu: pratinjau menjalankan WebView (WebView2), bukan UI Rust native Tavryne Code. Pratinjau baru berjalan setelah kamu menekan Lanjutkan; Batal tidak membuka apa pun. Kotak "Jangan tampilkan lagi" membuat pemberitahuan tidak muncul lagi.

@release 2026-11-15
@title en: File links for WSL and network folders
@title id: Tautan file untuk folder WSL dan jaringan
@en
Files in a WSL workspace or on a network share are now sent to Copilot and the
agents as proper `file://` links, the same form VS Code uses. A WSL path written
with forward slashes or mixed slashes is recognised as the same WSL folder, and
a `file://wsl.localhost/...` link printed in the terminal opens the file.
@id
File di workspace WSL atau di folder jaringan sekarang dikirim ke Copilot dan
agen sebagai tautan `file://` yang benar, bentuk yang sama dengan yang dipakai
VS Code. Path WSL yang ditulis dengan garis miring biasa atau campuran dikenali
sebagai folder WSL yang sama, dan tautan `file://wsl.localhost/...` yang
tercetak di terminal membuka filenya.

@release 2026-11-15
@title en: What's new shows only what is new
@title id: What's new hanya menampilkan yang baru
@en
What's new used to show the same entry after every update. Two things caused it:
the release notes it reads had not been updated with the latest changes, and when
nothing looked new it showed the newest entry again instead of nothing. Both are
fixed: the notes now carry every change in the changelog, and an entry is only
shown when the build that carries it is newer than the one before. If an update
brings no new entry, the page says there are no notes for this build.
@id
What's new dulu menampilkan entri yang sama setelah setiap update. Dua hal jadi
penyebabnya: catatan rilis yang dibacanya belum diperbarui dengan perubahan
terbaru, dan saat tidak ada yang tampak baru ia menampilkan lagi entri terbaru
bukannya tidak menampilkan apa-apa. Keduanya sudah diperbaiki: catatan sekarang
memuat setiap perubahan di changelog, dan sebuah entri hanya ditampilkan kalau
build yang membawanya lebih baru dari build sebelumnya. Kalau sebuah update tidak
membawa entri baru, halaman menyatakan tidak ada catatan untuk build ini.

@release 2026-11-15
@title en: Settings page: two panes, one section at a time
@title id: Halaman Settings: dua panel, satu seksi sekali tampil
@en
Settings is now two panes: a narrow navigation on the left lists Appearance,
Editor, WSL, AI agents and GitHub, Agent instructions, Keyboard shortcuts,
Updates, and About Tavryne Code, and the main area shows one section at a time.
Every setting is still there, with the same controls. Each section reads as one
bordered card: one row per setting, its title and a short description on the
left, the control at the right edge.

Switching sections fades the new one in over 160 ms, opacity only, so it costs
no layout pass per frame. Only the active section is built. A section whose
settings differ from the defaults carries a small dot on its nav row, so a
changed setting stays findable. Under the system's reduce-motion setting there
is no motion at all.
@id
Settings sekarang dua panel: navigasi sempit di kiri menampilkan Appearance,
Editor, WSL, AI agents and GitHub, Agent instructions, Keyboard shortcuts,
Updates, dan About Tavryne Code, dan area utama menampilkan satu seksi setiap kali.
Setiap pengaturan tetap ada, dengan kontrol yang sama. Setiap seksi dibaca sebagai
satu kartu berbingkai: satu baris per pengaturan, judul dan deskripsi singkat di
kiri, kontrol di tepi kanan.

Berpindah seksi memunculkan seksi baru dengan fade 160 ms, hanya opacity, jadi
tidak butuh layout pass per frame. Hanya seksi aktif yang dibangun. Seksi yang
pengaturannya berbeda dari bawaan membawa titik kecil di baris nav-nya, jadi
pengaturan yang berubah tetap mudah ditemukan. Di bawah pengaturan reduce-motion
sistem, tidak ada gerakan sama sekali.

@release 2026-11-14
@title en: Explorer context menu, inline names, compact Extensions
@title id: Menu konteks Explorer, nama inline, Extensions ringkas
@en
Right-click a file or folder in the Explorer opens a context menu, like VS Code:
New File, New Folder, Rename, Delete, Copy Path, Copy Relative Path, Reveal in
File Explorer. Right-clicking a row selects it first, so the highlight and the
menu act on the same row. New File, New Folder, and Rename no longer open a box
at the top of the Explorer: the name is typed in a row inside the tree itself.
Enter confirms, Esc cancels.

The Extensions list is compact: a smaller icon, name and version on one line,
the description on one line that ends with an ellipsis, and a small Install
button at the right edge. A new empty file opens clean, without the bar that said
the file is empty. Clicking a file in the sidebar while Settings is open now
shows that file right away.
@id
Klik kanan file atau folder di Explorer membuka menu konteks, seperti VS Code:
New File, New Folder, Rename, Delete, Copy Path, Copy Relative Path, Reveal in
File Explorer. Klik kanan sebuah baris memilihnya dulu, jadi sorotan dan menunya
menindak baris yang sama. New File, New Folder, dan Rename tidak lagi membuka
kotak di atas Explorer: namanya diketik di baris di dalam tree itu sendiri.
Enter mengonfirmasi, Esc membatalkan.

Daftar Extensions lebih ringkas: ikon lebih kecil, nama dan versi dalam satu
baris, deskripsi dalam satu baris yang berakhir dengan elipsis, dan tombol Install
kecil di tepi kanan. File baru yang kosong terbuka bersih, tanpa bar yang menyatakan
file itu kosong. Mengklik file di sidebar saat Settings terbuka kini langsung
menampilkan file itu.

@release 2026-11-14
@title en: GitHub Copilot inline completions
@title id: Inline completion GitHub Copilot
@en
The editor now suggests the next lines of code as ghost text, from GitHub
Copilot through the official Copilot language server. A suggestion appears dimmed
after the cursor a moment after you stop typing; Tab accepts it, Esc dismisses
it. Turn it on or off in **Settings > Editor > Copilot suggestions**, and sign
in in **Settings > AI agents and GitHub > GitHub Copilot**.

Tavryne Code stays a thin client: the server runs as its own process and does the
model work, so the editor stays native and light. Install it once with
`npm install -g @github/copilot-language-server` (needs Node.js 20.8 or later),
then sign in with a Copilot plan. Only the open file is sent to the server, as
the document sync the protocol requires.
@id
Editor sekarang menyarankan baris kode berikutnya sebagai ghost text, dari GitHub
Copilot lewat server bahasa Copilot resmi. Saran muncul redup setelah kursor
sesaat setelah kamu berhenti mengetik; Tab menerima, Esc menolak. Nyalakan atau
matikan di **Settings > Editor > Copilot suggestions**, dan masuk di
**Settings > AI agents and GitHub > GitHub Copilot**.

Tavryne Code tetap klien tipis: server berjalan sebagai prosesnya sendiri dan
mengerjakan model, jadi editor tetap native dan ringan. Pasang sekali dengan
`npm install -g @github/copilot-language-server` (butuh Node.js 20.8 atau lebih
baru), lalu masuk dengan paket Copilot. Hanya file yang terbuka dikirim ke server,
sebagai sinkronisasi dokumen yang dibutuhkan protokol.

@release 2026-11-14
@title en: WSL2 workspaces: commits keep their message
@title id: Workspace WSL2: commit menyimpan pesannya
@en
Committing from Source Control in a WSL2 folder no longer fails with "Aborting
commit due to empty commit message" when the helper is on: the message now
reaches git through the helper, the same way it already did through `wsl.exe`.
@id
Commit dari Source Control di folder WSL2 tidak lagi gagal dengan "Aborting
commit due to empty commit message" saat helper menyala: pesan sekarang sampai
ke git lewat helper, sama seperti sebelumnya lewat `wsl.exe`.

@release 2026-11-14
@title en: Code of Conduct and Security Policy
@title id: Code of Conduct dan Security Policy
@en
The repository now has a Code of Conduct and a Security Policy
(`CODE_OF_CONDUCT.md`, `SECURITY.md`). Security problems are reported privately
through GitHub Security Advisories, not in a public issue.
@id
Repositori sekarang punya Code of Conduct dan Security Policy
(`CODE_OF_CONDUCT.md`, `SECURITY.md`). Masalah keamanan dilaporkan secara pribadi
lewat GitHub Security Advisories, bukan di issue publik.

@release 2026-11-13
@title en: Pull requests open to everyone, with automatic checks
@title id: Pull request terbuka untuk semua, dengan pemeriksaan otomatis
@en
Pull requests from outside the Jashan Singla organization are no longer closed. Anyone
can fork, change and open one; CONTRIBUTING.md says how. Every pull request gets
a safety scan that only reads the diff (malware patterns, leaked secrets, Trojan
Source characters, committed executables, dependencies from outside crates.io,
outside changes to CI and build files), and a verdict that compares it with main
on the same runner: executable size, run time and peak memory, clippy and rustfmt
on the added lines, and new RustSec advisories.

Changes to CI, build, packaging, updater and network code ask the maintainers for
a review automatically (`.github/CODEOWNERS`). Each check leaves one comment that
updates on every push.
@id
Pull request dari luar organisasi Jashan Singla tidak lagi ditutup. Siapa saja bisa
fork, mengubah dan membukanya; CONTRIBUTING.md menjelaskan caranya. Setiap pull
request mendapat safety scan yang hanya membaca diff (pola malware, secret yang
bocor, karakter Trojan Source, executable yang di-commit, dependensi dari luar
crates.io, perubahan luar pada file CI dan build), dan verdict yang
membandingkannya dengan main di runner yang sama: ukuran executable, waktu jalan
dan memori puncak, clippy dan rustfmt pada baris yang ditambah, dan advisory
RustSec baru.

Perubahan pada kode CI, build, packaging, updater dan network meminta review dari
maintainer secara otomatis (`.github/CODEOWNERS`). Setiap pemeriksaan meninggalkan
satu komentar yang diperbarui setiap push.

@release 2026-11-13
@title en: WSL2 workspaces read through a helper in the distro
@title id: Workspace WSL2 membaca lewat helper di dalam distro
@en
A folder inside a **WSL2 distro** now reads and writes through a small helper
running **inside the distro**, instead of reaching it over Windows' 9p share.
Opening a folder, walking the tree, opening and saving a file, find-in-files and
git all go through it, so a home folder with 70,000 cache entries no longer takes
seconds to list. It is off by default: turn it on in **Settings > WSL**.

The helper is Tavryne Code itself, built for Linux, from the release of the build that
is running: the two are always the same version and nothing extra ships. It is
installed once per build in `~/.tavrynecode/helper/<build>/`. If it cannot be
installed or started, everything falls back to the `\\wsl.localhost\...` path, so
the folder still opens and saves.
@id
Folder di dalam **distro WSL2** sekarang membaca dan menulis lewat helper kecil
yang berjalan **di dalam distro**, bukan lewat share 9p Windows. Membuka folder,
menelusuri tree, membuka dan menyimpan file, find-in-files, dan git semuanya lewat
helper itu, jadi home folder dengan 70.000 entri cache tidak lagi butuh beberapa
detik untuk didaftar. Fitur ini mati secara bawaan: nyalakan di **Settings > WSL**.

Helper-nya adalah Tavryne Code sendiri, dibangun untuk Linux, dari rilis build yang
sedang berjalan: keduanya selalu versi yang sama dan tidak ada yang perlu diunduh
terpisah. Ia dipasang sekali per build di `~/.tavrynecode/helper/<build>/`. Kalau
helper gagal dipasang atau dijalankan, semuanya kembali ke path
`\\wsl.localhost\...`, jadi folder tetap terbuka dan tersimpan.

@release 2026-11-13
@title en: WSL2 workspaces
@title id: Workspace WSL2
@en
A folder that lives inside a **WSL2 distro** opens like any other. Files are read and
written through `\\wsl.localhost\...`, while the **terminal**, **Run** and **git** run
inside the distro, so the paths, line endings and toolchains are the Linux ones. The
status bar says `WSL: Ubuntu`, and **File > Open Folder in WSL...** lists the distros
that are installed.

What it does not do yet: no language server (Tavryne Code has none), no interactive terminal
(the terminal runs one line at a time), and no file watcher (there is none). A folder
under `/mnt/c` works but is slow, so keep the repo in the Linux filesystem.
@id
Folder yang ada di dalam **distro WSL2** terbuka seperti folder biasa. File dibaca dan
ditulis lewat `\\wsl.localhost\...`, sementara **terminal**, **Run**, dan **git** berjalan
di dalam distro, jadi path, line ending, dan toolchain yang dipakai adalah milik Linux.
Status bar menunjukkan `WSL: Ubuntu`, dan **File > Buka Folder di WSL...** menampilkan
distro yang terpasang.

Yang belum: belum ada language server (Tavryne Code memang belum punya), terminal belum
interaktif (terminal menjalankan satu baris sekaligus), dan belum ada file watcher
(memang belum ada). Folder di `/mnt/c` bisa dibuka tapi lambat, jadi simpan repo di
filesystem Linux.

@release 2026-11-13
@title en: Big files no longer freeze the window
@title id: File besar tidak lagi membekukan jendela
@en
Opening or saving a file over 256 KB now happens on a background thread, so the window
keeps drawing while a large file, a network share or a slow disk is read. Small files
still open the moment you click them, and a save that finishes late no longer hides
newer unsaved text.
@id
Membuka atau menyimpan file di atas 256 KB sekarang berjalan di thread latar, jadi
jendela tetap menggambar saat file besar, folder jaringan, atau disk lambat dibaca.
File kecil tetap terbuka begitu diklik, dan simpan yang selesai terlambat tidak lagi
menyembunyikan teks baru yang belum disimpan.

@release 2026-11-13
@title en: Markdown files draw themselves
@title id: File Markdown menggambar dirinya sendiri
@en
A **Markdown** file (README.md first of all) opens as text with a small bar above it:
**Preview** draws it the way GitHub shows it (headings, tables, lists, local images,
GitHub's `> [!NOTE]` callouts), **Source** goes back to editing. The editor keeps the
real text, so edits land in the drawing when you switch back. Flux documents keep their
own Preview and Source, unchanged.
@id
File **Markdown** (README.md yang pertama) terbuka sebagai teks dengan satu bar kecil di
atasnya: **Preview** menggambarnya seperti yang GitHub tampilkan (judul, tabel, daftar,
gambar lokal, callout `> [!NOTE]` milik GitHub), **Source** kembali ke penyuntingan.
Editornya tetap memegang teks aslinya, jadi editanmu muncul di gambar saat berpindah
kembali. Dokumen Flux tetap punya Preview dan Source sendiri, tidak berubah.

@release 2026-11-13
@title en: Two new color themes, TavryneBlue and TavryneBlue Dark
@title id: Dua tema warna baru, TavryneBlue dan TavryneBlue Dark
@en
**TavryneBlue** joins the color themes, with a dark companion. The light one uses a
mist water canvas, white surfaces, riverbed ink text and one river
current blue accent (`#0369A1`). **TavryneBlue Dark** is the same river at night: riverbed
ink surfaces with the accent lifted so it reads on the dark canvas. Pick either from
the theme menu in the status bar, cycle to them with `Ctrl+K Ctrl+T`, or choose their
cards in Settings. Every text on both passes the contrast the other themes are held
to, and a test now keeps every theme to that bar.
@id
**TavryneBlue** bergabung ke tema warna, bersama versi gelapnya. Yang terang memakai palet
kanvas air berkabut, permukaan putih, teks tinta dasar sungai, dan satu
aksen biru arus sungai (`#0369A1`). **TavryneBlue Dark** adalah sungai yang sama di malam
hari: permukaan tinta dasar sungai dengan aksen dinaikkan agar terbaca di kanvas gelap.
Pilih salah satu dari menu tema di status bar, siklus dengan `Ctrl+K Ctrl+T`, atau
kartunya di Settings. Setiap teks di keduanya lolos kontras yang dipegang tema lain,
dan sebuah test sekarang menjaga setiap tema di standar itu.
@release 2026-11-11
@title en: Our own Live Share relay, and a README in two languages
@title id: Relay Live Share sendiri, dan README dalam dua bahasa
@en
**Live Share** now goes through Jashan Singla's own relay at `live.jashansingla.com` before it falls
back to the free public one. The panel says which is in use: **Relay (Jashan Singla)** when it is
ours, **Relay (public)** when the fallback carries the session. Ours is faster and has a
bandwidth ceiling, so it stops rather than runs up a bill.

Shared sessions now refuse to send what should never leave a PC: environment files,
private keys, `credentials*`, `.envrc`, and build folders like `node_modules`, `target`
and `.git`, even when a guest asks for one by name on Windows paths that try to escape the
shared folder.

The **README** and the Flux guide come in English and Indonesian (`README.id.md`,
`docs/flux.id.md`), with English first because that is what a first-time reader needs.
The README link at the top switches between them.
@id
**Live Share** sekarang lewat relay milik Jashan Singla di `live.jashansingla.com` sebelum beralih
ke relay publik gratis. Panelnya menunjukkan mana yang dipakai: **Relay Jashan Singla** saat
memakai milik kita, **Relay publik** saat cadangannya yang membawa sesi. Yang punya kita
lebih cepat dan punya batas bandwidth, jadi ia berhenti alih-alih menagih.

Sesi berbagi sekarang menolak mengirim hal yang tidak boleh keluar dari PC: file
environment, kunci privat, `credentials*`, `.envrc`, dan folder build seperti
`node_modules`, `target`, serta `.git`, bahkan saat tamu memintanya dengan nama yang tepat
lewat path Windows yang mencoba keluar dari folder berbagi.

**README** dan panduan Flux tersedia dalam bahasa Inggris dan Indonesia (`README.id.md`,
`docs/flux.id.md`), dengan bahasa Inggris lebih dulu karena itu yang dibutuhkan pembaca
pertama kali. Tautan di atas README berpindah antara keduanya.

@release 2026-11-11
@title en: The agent asks before it acts
@title id: Agent bertanya sebelum bertindak
@en
Before the agent **runs a command** or changes a file, a card in the chat shows exactly what it
wants to do and it **waits for your answer**. The taskbar button flashes while Tavryne Code is in
the background. **Full access** is one switch in the agent's new **settings dialog** (the gear
in the panel's title row).

The message box fits a **narrow panel**, the model list **lines up** in columns, and free
models say so under Usage. Text in the **terminal can be selected and copied**, and clicking a
menu over the chat no longer selects its text.
@id
Sebelum agent **menjalankan perintah** atau mengubah file, kartu di chat menunjukkan persis apa
yang mau dilakukan dan agent **menunggu jawabanmu**. Tombol taskbar berkedip saat Tavryne Code di
belakang. **Akses penuh** cukup satu switch di **dialog pengaturan** agent yang baru (gear di
baris judul panel).

Kotak pesan muat di **panel sempit**, daftar model **rapi** dalam kolom, dan model gratis
ditandai di Usage. Teks di **terminal bisa diblok dan disalin**, dan klik menu di atas chat
tidak lagi memblok teksnya.

@release 2026-11-10
@title en: A Windows installer and a macOS build
@title id: Installer Windows dan build macOS
@en
Windows releases have an installer: `Tavryne Code-<build>-windows-x64-setup.exe`. It
installs for your account without admin rights in `%USERPROFILE%\.tavrynecode\app`
(where Tavryne Code updates itself), adds Start Menu and Desktop shortcuts and an
entry in Settings > Apps with a working Uninstall, and offers to open Tavryne Code
when it is done. The ZIP stays for a portable copy (and for the built-in
updater).

Tavryne Code runs on macOS 11 and newer: `Tavryne Code-<build>-macos-universal.dmg`, one
app for Apple silicon and Intel. It updates itself like the other builds. It is
signed ad hoc, not notarized, so the first open asks once (Privacy & Security >
Open Anyway).
@id
Rilis Windows punya installer: `Tavryne Code-<build>-windows-x64-setup.exe`. Ia
terpasang untuk akunmu tanpa hak admin di `%USERPROFILE%\.tavrynecode\app` (tempat
Tavryne Code memperbarui dirinya), menambah shortcut Start Menu dan Desktop dan entri
di Settings > Apps dengan Uninstall yang berfungsi, dan menawarkan membuka
Tavryne Code setelah selesai. ZIP tetap ada untuk salinan portable (dan untuk updater
bawaan).

Tavryne Code berjalan di macOS 11 ke atas: `Tavryne Code-<build>-macos-universal.dmg`,
satu app untuk Apple silicon dan Intel. Ia memperbarui diri seperti build lain.
Ia ditandatangani secara ad hoc, bukan notarized, jadi pembukaan pertama bertanya
sekali (Privacy & Security > Open Anyway).

@release 2026-11-10
@title en: The terminal reads like a normal terminal
@title id: Terminal terbaca seperti terminal biasa
@en
The Terminal tab has no separate input bar any more: the prompt (`folder ❯ `)
is the line right after the output, like Windows Terminal or VS Code. A click
anywhere in the terminal puts the caret at the prompt (links to errors still open
the file). Each command stays in the scrollback as the prompt it was typed at,
so it is clear where one command starts.

The folder in the prompt is cut from the left (`...\Project\app`, the whole path
on hover), only the folder's name on a narrow panel. The prompt is never cut off
at the bottom: the log shrinks above it, and a resized panel stays scrolled to
the newest lines.
@id
Tab Terminal tidak lagi punya bar input terpisah: prompt (`folder ❯ `) adalah
baris tepat setelah output, seperti Windows Terminal atau VS Code. Klik di mana
saja di terminal menaruh caret di prompt (tautan ke error tetap membuka file).
Setiap perintah tetap di scrollback sebagai prompt tempat ia diketik, jadi jelas
di mana satu perintah mulai.

Folder di prompt dipotong dari kiri (`...\Project\app`, path lengkap saat hover),
hanya nama folder di panel sempit. Prompt tidak pernah terpotong di bawah: log
menyusut di atasnya, dan panel yang diubah ukurannya tetap menggulir ke baris
terbaru.

@release 2026-11-10
@title en: The taskbar shows the new icon; lighter debug builds
@title id: Taskbar menampilkan ikon baru; build debug lebih ringan
@en
After an update or a reinstall, Windows kept showing the old blue icon on the
taskbar and in Start, because the shell caches a shortcut's icon by the exe's
path. The updater now tells the shell the exe changed (and again on the first
start after an update), and the installer refreshes the icon cache.

Debug builds keep line numbers for Tavryne Code's own code and no debug info for
the dependencies: the local build cache went from 48 GB to 2.5 GB. Release
builds are unchanged.
@id
Setelah update atau install ulang, Windows terus menampilkan ikon biru lama di
taskbar dan Start, karena shell menyimpan cache ikon shortcut berdasarkan path
exe. Updater sekarang memberi tahu shell bahwa exe berubah (dan lagi saat start
pertama setelah update), dan installer menyegarkan cache ikon.

Build debug menyimpan nomor baris untuk kode Tavryne Code sendiri dan tanpa info debug
untuk dependensi: cache build lokal menyusut dari 48 GB menjadi 2,5 GB. Build
rilis tidak berubah.

@release 2026-11-10
@title en: A calmer chat, an effort slider you can drag
@title id: Chat lebih tenang, slider effort yang bisa digeser
@en
Scroll up while the agent answers and the chat **stays where you put it**; scroll back down
and it follows again. Opened thoughts stay on the timeline, and every step's time lines up.

**Drag** the effort slider, see each model's **token limits**, and spot **free** models at a
glance. Attached images show a **preview**, and a long row of attachments scrolls sideways.
@id
Scroll ke atas saat agent menjawab dan chat **tetap di posisimu**; scroll ke bawah lagi dan
chat kembali mengikuti. Thought yang dibuka tetap di garis langkah, dan waktu tiap langkah
sejajar.

**Geser** slider effort, lihat **batas token** tiap model, dan kenali model **gratis** sekilas.
Gambar yang dilampirkan punya **preview**, dan deretan lampiran yang panjang bisa digeser ke
samping.

@release 2026-11-10
@title en: Watch the agent work, step by step
@title id: Lihat agent bekerja, langkah demi langkah
@en
What the agent does now reads as one line of steps: **thinking**, **reading** a file,
**editing**, **running** a command, **searching**. The step in progress moves; when it ends it
says what it did and how long it took.

The **Run** view, the **Output** panel and **Live share** are redesigned: one main button per
project, clearer build results, and two simple choices to host or join a session.
@id
Apa yang dikerjakan agent sekarang terbaca sebagai satu garis langkah: **berpikir**,
**membaca** file, **mengedit**, **menjalankan** perintah, **mencari**. Langkah yang sedang
berjalan bergerak; begitu selesai, ia menyebut apa yang dikerjakan dan berapa lama.

View **Run**, panel **Output** dan **Live share** didesain ulang: satu tombol utama per proyek,
hasil build yang lebih jelas, dan dua pilihan sederhana untuk host atau gabung ke sesi.

@release 2026-11-10
@title en: See your usage, and pick effort with a slider
@title id: Lihat pemakaianmu, dan atur effort dengan slider
@en
The agent panel shows how full the chat's context is under the message box. Click it (or
the gauge button) to see your plan's limits, when they reset, and what this session cost,
without typing `/usage`.

Effort is now a **slider** that starts at **medium**, and Claude's models are grouped by
generation with their price, newest first. When the agent searches the web, you see what it
searched and the sources it found.
@id
Panel agent menampilkan seberapa penuh konteks chat di bawah kotak pesan. Klik (atau tombol
gauge) untuk melihat limit paketmu, kapan reset, dan biaya sesi ini, tanpa mengetik `/usage`.

Effort sekarang berupa **slider** yang mulai dari **medium**, dan model Claude dikelompokkan
per generasi beserta harganya, dari yang terbaru. Saat agent mencari di web, kamu bisa melihat
apa yang dicari dan sumber yang ditemukan.

@release 2026-11-10
@title en: Extensions, and Minecraft plugins built in one click
@title id: Ekstensi, dan plugin Minecraft di-build sekali klik
@en
The new **Extensions** view (**Ctrl+Shift+X**) adds what your projects need: Paper
plugins, Bedrock add-ons, Gradle, Maven, Node.js, Rust, Python, Go, C/C++ and .NET. Install
one and the **Run** view gets its buttons: Build, Build & deploy, Start server, Pack, and
more. Paper plugins build with the Java version the project asks for, deploy under their own
name, and replace their older copy in the server's plugins folder.

The agent list has **OpenCode 2**, and the theme name in the status bar now opens the themes.
@id
View **Ekstensi** yang baru (**Ctrl+Shift+X**) menambahkan apa yang dibutuhkan proyekmu:
plugin Paper, add-on Bedrock, Gradle, Maven, Node.js, Rust, Python, Go, C/C++ dan .NET.
Pasang satu, dan view **Run** mendapat tombolnya: Build, Build & deploy, Nyalakan server,
Pack, dan lainnya. Plugin Paper di-build dengan versi Java yang diminta proyeknya, dideploy
dengan namanya sendiri, dan menggantikan salinan lamanya di folder plugins server.

Daftar agent sekarang punya **OpenCode 2**, dan nama tema di status bar bisa diklik untuk memilih tema.

@release 2026-11-10
@title en: See new commits before you pull
@title id: Lihat commit baru sebelum pull
@en
**Source Control** now checks the remote every few minutes. When it has commits you
don't, an **Incoming** section lists them: open one to see the files it changed, and a file
to see its diff. **Pull** brings them in. A blue dot on the Source Control icon tells you
there is something new.

The update notice is smaller, and if you close it, an **Update** button waits in the title bar.
This page now shows the **build** each change came in.
@id
**Source Control** sekarang mengecek remote setiap beberapa menit. Kalau ada commit yang
belum kamu punya, bagian **Masuk** menampilkannya: buka satu commit untuk melihat file yang
diubah, lalu buka file untuk melihat diff-nya. **Pull** menariknya. Titik biru di ikon Source
Control menandakan ada yang baru.

Notifikasi update lebih kecil, dan kalau ditutup, tombol **Update** tetap ada di title bar.
Halaman ini sekarang menampilkan **build** tempat setiap perubahan masuk.

@release 2026-11-10
@title en: Agents can use a browser
@title id: Agent bisa memakai browser
@en
Agents can now **open web pages** in the Chrome, Brave or Edge on your PC: click, type,
read the console and network, and take screenshots. It uses its own profile, so your
cookies and passwords stay yours. Choose the browser in **Agent settings > Browser**.

The message box is tidier: a context chip you close goes away (a **+** brings it back),
and the chips stay on one line.
@id
Agent sekarang bisa **membuka halaman web** di Chrome, Brave atau Edge di PC-mu: klik,
mengetik, membaca console dan jaringan, serta mengambil screenshot. Browser memakai profil
tersendiri, jadi cookie dan password-mu tetap aman. Pilih browsernya di **Pengaturan agent >
Browser**.

Kotak pesan lebih rapi: chip konteks yang ditutup langsung hilang (tombol **+**
mengembalikannya), dan chip tetap dalam satu baris.

@release 2026-11-10
@title en: Flux documents open drawn
@title id: Dokumen Flux terbuka langsung ter-render
@en
Open a `.flux` file and it shows **drawn**: images with a size and a dark-theme version,
images side by side, videos, **flowcharts**, callouts, collapsible sections, columns and
a table of contents. **Source** shows the text; **Save as Markdown** writes a copy GitHub
can show.

Long documents stay light: only what is on screen is drawn, so a million lines with a
200,000-row table opens in a third of a second.
@id
Buka file `.flux` dan isinya langsung tampil **ter-render**: gambar dengan ukuran dan versi
tema gelap, gambar berdampingan, video, **flowchart**, callout, bagian yang bisa dilipat,
kolom, dan daftar isi. **Sumber** menampilkan teksnya; **Simpan sebagai Markdown** menulis
salinan yang bisa ditampilkan GitHub.

Dokumen panjang tetap ringan: hanya yang tampil di layar yang digambar, jadi satu juta baris
dengan tabel 200.000 baris terbuka dalam sepertiga detik.

@release 2026-11-10
@title en: Live share has its own page
@title id: Live share punya halaman sendiri
@en
The people icon now opens **Live share** as a full page in the editor, with room for the
invite code, every way in, the people in the session and their edits. On a wide window
the cards sit side by side; on a narrow one they stack.
@id
Ikon orang sekarang membuka **Live share** sebagai halaman penuh di editor, cukup luas untuk
kode undangan, semua jalur masuk, orang-orang di sesi dan edit mereka. Di jendela lebar
kartunya berdampingan; di jendela sempit bertumpuk.

@release 2026-11-10
@title en: Tidier agent menus, and models for GitHub Copilot
@title id: Menu agent lebih rapi, dan model untuk GitHub Copilot
@en
The agent, model, mode and permission menus now share one look and stay inside the
agent panel: the agent list opens under its title, the others right above the message
box. Long lists have a **search box**, and the arrow keys, Enter and Esc work.

- The agent list says which agent is **On** and which are **Off**, one line each.
- **GitHub Copilot** now has a model menu: pick one and Copilot restarts with it, in the
  same chat.
@id
Menu agent, model, mode dan izin sekarang tampil seragam dan tetap di dalam panel agent:
daftar agent terbuka di bawah judulnya, yang lain tepat di atas kotak pesan. Daftar yang
panjang punya **kotak pencarian**, dan tombol panah, Enter serta Esc bisa dipakai.

- Daftar agent menunjukkan agent mana yang **Nyala** dan mana yang **Mati**, satu baris per agent.
- **GitHub Copilot** sekarang punya menu model: pilih satu dan Copilot dimulai ulang
  dengan model itu, di chat yang sama.

@release 2026-11-10
@title en: Live share works over the internet now
@title id: Live share sekarang bisa lewat internet
@en
Friends outside your network can join your session, with no VPN and no server to rent.
When you click **Start hosting**, Tavryne Code opens every way in it can and shows each one in
the panel:

- **Same network**: your Wi-Fi or LAN.
- **Router port (UPnP)**: asks your router to open the port, like a game server does.
- **Public IPv6**: when your provider gives your PC one.
- **Relay (bore.pub)**: a free public tunnel that works behind any router. It only passes
  bytes already encrypted with the invite code's secret.

The invite code holds every address that opened, and the guest's Tavryne Code tries them all
at once. Untick **Let people join over the internet** to keep a session on your network.
@id
Teman di luar jaringanmu bisa ikut sesi, tanpa VPN dan tanpa sewa server. Saat kamu klik
**Mulai jadi host**, Tavryne Code membuka semua jalur masuk yang bisa dibuka dan menampilkan
masing-masing di panel:

- **Jaringan yang sama**: Wi-Fi atau LAN-mu.
- **Port router (UPnP)**: meminta router membuka port, seperti server game.
- **IPv6 publik**: kalau provider memberi PC-mu alamat IPv6.
- **Relay (bore.pub)**: tunnel publik gratis yang tembus router apa pun. Relay hanya
  meneruskan data yang sudah terenkripsi dengan rahasia di kode undangan.

Kode undangan memuat semua alamat yang terbuka, dan Tavryne Code tamu mencoba semuanya sekaligus.
Hapus centang **Izinkan bergabung lewat internet** supaya sesi hanya di jaringanmu.

@release 2026-11-10
@title en: What's new before you update
@title id: Lihat yang baru sebelum update
@en
**What's new** on the update card now opens here: every build between yours and the new
one, what each changed, and *Update and restart* on the same page.
@id
**Yang baru** di kartu update sekarang terbuka di sini: semua build antara punyamu dan yang
baru, apa yang berubah di tiap build, dan *Perbarui dan buka ulang* di halaman yang sama.

@release 2026-11-10
@title en: Live share: code together, with your PC as the server
@title id: Live share: ngoding bareng, PC kamu jadi servernya
@en
Open **Live share** (the people icon in the activity bar), click **Start hosting**, and
send the invite code. Whoever pastes it joins your folder and you type in the same files
at the same time; edits merge so everyone ends with the same text.

- The panel shows who is in the session and the file and line each person is on.
- **Activity** lists every person's edits with a diff. An edit made by an AI agent says
  so, with the agent, model, effort and mode, so you can tell which model wrote what.
- Edits go straight between your PC and theirs, encrypted with the code's secret. Over the
  internet, forward TCP port 47615 on your router to your PC.
@id
Buka **Live share** (ikon orang di activity bar), klik **Mulai jadi host**, lalu kirim
kode undangannya. Siapa pun yang menempelkan kode itu masuk ke folder kamu dan kalian
mengetik di file yang sama secara bersamaan; edit digabung sehingga teksnya sama di semua
PC.

- Panelnya menampilkan siapa saja di sesi dan file serta baris yang sedang dibuka
  masing-masing.
- **Aktivitas** memuat edit tiap orang beserta diff-nya. Edit dari agent AI ditandai,
  lengkap dengan agent, model, effort dan mode-nya, jadi kelihatan model mana yang menulis
  apa.
- Edit dikirim langsung antara PC kamu dan PC mereka, terenkripsi dengan rahasia di
  kodenya. Lewat internet, teruskan port TCP 47615 di router ke PC kamu.

@release 2026-11-10
@title en: Less memory: 72 MB reserved, about 1 MB in Task Manager when idle
@title id: Memori lebih kecil: 72 MB dipesan, sekitar 1 MB di Task Manager saat idle
@en
Tavryne Code now **reserves 72 MB instead of 121 MB**, and once idle Task Manager shows about
**1 MB** (about 5 MB after a click). On the same PC Zed 1.27 reserves 153 MB and shows 69 MB.

- The window-sized textures GPUI keeps for drawing curved shapes (one of them 4x
  multisampled) are now made only while something curved is on screen, and the window
  keeps two frame buffers instead of three.
- 6 s after start, and after 15 s in the background, Tavryne Code hands the memory it isn't
  using back to Windows. It comes back, a few milliseconds' worth, when needed.
@id
Tavryne Code sekarang **memesan 72 MB, bukan 121 MB**, dan saat idle Task Manager menunjukkan
sekitar **1 MB** (sekitar 5 MB setelah satu klik). Di PC yang sama Zed 1.27 memesan 153 MB
dan menunjukkan 69 MB.

- Tekstur seukuran jendela yang disiapkan GPUI untuk menggambar bentuk lengkung (salah
  satunya 4x multisample) sekarang hanya dibuat saat ada bentuk lengkung di layar, dan
  jendela memakai dua frame buffer, bukan tiga.
- 6 detik setelah dibuka, dan setelah 15 detik di belakang jendela lain, Tavryne Code
  mengembalikan memori yang tidak dipakai ke Windows. Memorinya kembali saat dibutuhkan,
  hanya beberapa milidetik.

@release 2026-11-10
@title en: A calmer look, any ACP agent in one click, agents that ask, and VS Code's shortcuts
@title id: Tampilan lebih tenang, semua agent ACP sekali klik, agent yang bisa bertanya, dan shortcut VS Code
@en
### A new icon and calmer colors

The icon is the Tavryne mark: a warm orange symbol on an ink background, used across the app and website.

TavryneDark is now ink and ivory with one muted ochre accent, instead of crimson on every
button. TavryneCream uses umber on paper, and TavryneRed became a quieter oxblood. Every text
color still passes WCAG AA (4.5:1).

### Agents: the whole ACP registry

- The agent menu lists every agent in the [ACP registry](https://agentclientprotocol.com):
  Claude Agent, Codex, Gemini CLI, GitHub Copilot, Cursor, Qwen Code, goose and more,
  each with **its own icon** from the registry.
- An agent that is not on your PC has a **download button**. Tavryne Code installs it into
  `~/.tavrynecode/agents`, checks the registry's SHA-256, and starts it only while you use
  the panel. npm agents stay out of your global npm.
- Installing shows a **liquid ring** that fills with the real byte count, then a **box
  that opens** as each file is unpacked. A failed install says why, in plain words, with
  *Try again*.
- **Model, mode and permissions** are dropdowns under the message box. Effort sits in the
  model menu.

### VS Code's shortcuts

| Shortcut | Does |
| --- | --- |
| `Ctrl+Shift+P` / `F1` | Command Palette, every command with its keys |
| `Ctrl+G` | Go to Line (`:12` or `:12:5` in the box) |
| `Ctrl+/` | Toggle line comment |
| `Alt+Up` / `Alt+Down` | Move line |
| `Shift+Alt+Up` / `Down` | Copy line |
| `Ctrl+Shift+K` | Delete line |
| `Ctrl+Enter` / `Ctrl+Shift+Enter` | New line below / above |
| `Ctrl+Shift+T` | Reopen the closed tab |
| `Ctrl+K Ctrl+W` | Close all tabs |
| `Alt+Z` | Word wrap |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | Editor font bigger / smaller / reset |
| `Ctrl+PageUp` / `PageDown` | Previous / next tab |

### The agent can ask you

When an agent needs a decision, it asks in a card above the message box: options
lettered **A, B, C, D**, each with its explanation, and **Type my own answer** for
anything else. One question with one choice answers on a click. This is the ACP
*elicitation* request, the same one Claude Agent and OpenCode use for their questions.

- The welcome screen lists the running agent's **skills and commands**; a click puts
  `/name` in the message box.
- Removing an agent asks you to **type its name twice**, so the wrong one can't go.
- Settings > **Agent instructions (soul files)** lists the files each installed agent
  reads for its standing instructions (`AGENTS.md`, `CLAUDE.md`, `GEMINI.md` and so on),
  with Open, or Create when one is missing.
- The agent is told which language the interface is in, so it answers in Indonesian when
  Tavryne Code is in Indonesian and the message doesn't say otherwise.

### More settings

Editor font, line numbers, code folding, auto-closing brackets, smart indent, cursor
padding and scrolling past the last line are now in Settings > Editor, and Settings >
Keyboard shortcuts lists every command with its keys.

### Start-up, measured

On the PC this was built on, Tavryne Code shows its window about **0.2 s** after launch and
uses about 95 MB of memory 5 s later, in one process. About 25 ms of that start is
Tavryne Code's own work; the rest is Windows and GPU set-up. Finding installed agents runs on
a separate thread while the window opens.
@id
### Ikon baru dan warna yang lebih tenang

Ikonnya adalah mark Tavryne: simbol oranye hangat di atas latar tinta, dipakai di app dan website.

TavryneDark sekarang tinta dan gading dengan satu aksen oker yang redup, tidak lagi merah
crimson di setiap tombol. TavryneCream memakai cokelat tua di atas kertas, dan TavryneRed jadi
oxblood yang lebih kalem. Semua warna teks tetap lolos WCAG AA (4.5:1).

### Agent: seluruh registry ACP

- Menu agent memuat semua agent di [registry ACP](https://agentclientprotocol.com):
  Claude Agent, Codex, Gemini CLI, GitHub Copilot, Cursor, Qwen Code, goose dan lainnya,
  masing-masing dengan **ikonnya sendiri** dari registry.
- Agent yang belum ada di PC punya **tombol unduh**. Tavryne Code memasangnya ke
  `~/.tavrynecode/agents`, mengecek SHA-256 dari registry, dan hanya menjalankannya saat panel
  dipakai. Agent npm tidak masuk ke npm global kamu.
- Saat memasang, muncul **cincin cairan** yang terisi sesuai byte yang benar-benar
  terunduh, lalu **kotak yang terbuka** saat tiap file dibongkar. Kalau gagal, alasannya
  ditulis jelas, dengan tombol *Coba lagi*.
- **Model, mode dan izin** jadi dropdown di bawah kotak pesan. Effort ada di menu model.

### Shortcut VS Code

| Shortcut | Fungsi |
| --- | --- |
| `Ctrl+Shift+P` / `F1` | Command Palette, semua perintah beserta tombolnya |
| `Ctrl+G` | Ke baris tertentu (`:12` atau `:12:5` di kotaknya) |
| `Ctrl+/` | Komentar baris |
| `Alt+Up` / `Alt+Down` | Pindahkan baris |
| `Shift+Alt+Up` / `Down` | Salin baris |
| `Ctrl+Shift+K` | Hapus baris |
| `Ctrl+Enter` / `Ctrl+Shift+Enter` | Baris baru di bawah / di atas |
| `Ctrl+Shift+T` | Buka lagi tab yang ditutup |
| `Ctrl+K Ctrl+W` | Tutup semua tab |
| `Alt+Z` | Word wrap |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | Font editor lebih besar / kecil / reset |
| `Ctrl+PageUp` / `PageDown` | Tab sebelumnya / berikutnya |

### Agent bisa bertanya ke kamu

Saat agent butuh keputusan, dia bertanya lewat kartu di atas kotak pesan: pilihan
berhuruf **A, B, C, D**, masing-masing dengan penjelasannya, dan **Ketik jawaban sendiri**
untuk yang lain. Satu pertanyaan dengan satu pilihan langsung terjawab sekali klik. Ini
permintaan *elicitation* dari ACP, sama dengan yang dipakai Claude Agent dan OpenCode.

- Layar sambutan memuat **skill dan perintah** dari agent yang sedang jalan; klik untuk
  menaruh `/nama` di kotak pesan.
- Menghapus agent memintamu **mengetik namanya dua kali**, supaya tidak salah hapus.
- Pengaturan > **Instruksi agent (file soul)** memuat file yang dibaca tiap agent untuk
  instruksi tetapnya (`AGENTS.md`, `CLAUDE.md`, `GEMINI.md` dan lainnya), dengan tombol
  Buka, atau Buat kalau belum ada.
- Agent diberi tahu bahasa antarmuka, jadi dia menjawab dalam Bahasa Indonesia saat
  Tavryne Code memakai Bahasa Indonesia dan pesannya tidak meminta bahasa lain.

### Pengaturan tambahan

Font editor, nomor baris, code folding, tutup kurung otomatis, indentasi pintar, jarak
kursor dan scroll melewati baris terakhir sekarang ada di Pengaturan > Editor, dan
Pengaturan > Shortcut keyboard memuat semua perintah beserta tombolnya.

### Waktu buka, diukur

Di PC tempat build ini dibuat, jendela Tavryne Code muncul sekitar **0,2 detik** setelah
dibuka dan memakai sekitar 95 MB memori 5 detik kemudian, dalam satu proses. Sekitar
25 ms dari waktu itu adalah kerja Tavryne Code sendiri; sisanya persiapan Windows dan GPU.
Pencarian agent yang terpasang berjalan di thread terpisah selama jendela dibuka.

@release 2026-11-09
@title en: Update card polish
@title id: Kartu update lebih rapi
@en
The update card names the new build on its own line and the installed one below
it. Its notes show the first sentence of each point instead of cutting lines
mid-sentence.
@id
Kartu update menuliskan nama build baru di barisnya sendiri dan yang terpasang
di bawahnya. Catatannya menampilkan kalimat pertama tiap poin, bukan memotong
baris di tengah kalimat.

@release 2026-11-09
@title en: About section, title bar fix and the first public build
@title id: Bagian About, perbaikan title bar, dan build publik pertama
@en
- Tavryne Code is public and builds for **Windows x64 and Linux x64** on every change.
- A card offers each new build; one click downloads it, swaps the program and restarts.
- Settings > About Tavryne Code links to the repository, the issue form and the changelog.
- The title bar search box no longer covers the Help menu in Indonesian.
@id
- Tavryne Code sekarang publik dan di-build untuk **Windows x64 dan Linux x64** di setiap
  perubahan.
- Kartu update menawarkan build baru; sekali klik mengunduh, mengganti program dan
  membuka ulang.
- Pengaturan > Tentang Tavryne Code berisi tautan ke repository, form issue dan changelog.
- Kotak pencarian di title bar tidak lagi menutupi menu Bantuan dalam Bahasa Indonesia.
