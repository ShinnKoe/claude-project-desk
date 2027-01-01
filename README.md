# Claude Project Desk

**Studio code + Claude trong cùng một ứng dụng desktop Windows.**

Claude Project Desk ghép một studio lập trình gọn nhẹ (cây file, nhiều tab Monaco, tìm kiếm trong dự án, xem diff, terminal PowerShell thật, bảng Git) ở bên trái với khung `claude.ai` chạy trong WebView2 ở bên phải. Bạn tự đăng nhập và tự trò chuyện với Claude như trong trình duyệt — ứng dụng **không** tự động hóa, **không** chèn script vào trang và **không** đọc cookie, mật khẩu hay phiên đăng nhập.

- [Tính năng](#tính-năng)
- [Cài đặt](#cài-đặt)
- [Tự build từ mã nguồn](#tự-build-từ-mã-nguồn)
- [Hướng dẫn sử dụng](#hướng-dẫn-sử-dụng)
- [Đăng nhập Claude bằng Google](#đăng-nhập-claude-bằng-google)
- [Tải file về → xem lại → áp dụng → hoàn tác](#tải-file-về--xem-lại--áp-dụng--hoàn-tác)
- [Git & GitHub](#git--github)
- [Dữ liệu lưu trên máy & mô hình bảo mật](#dữ-liệu-lưu-trên-máy--mô-hình-bảo-mật)
- [Giới hạn đã biết](#giới-hạn-đã-biết)
- [Kiểm thử](#kiểm-thử)
- [Cấu trúc dự án](#cấu-trúc-dự-án)
- [Xử lý sự cố](#xử-lý-sự-cố)
- [Giấy phép](#giấy-phép)

---

## Tính năng

### Dự án & hồ sơ Claude (profiles)

- Tạo dự án mới trong thư mục cha tùy chọn, hoặc **nhận nuôi** (adopt) một thư mục source đã có.
- Mở dự án từ **file dự án** `.claude-project.json` (mang theo máy khác): file chỉ chứa tên, thư mục source tương đối, danh sách profile đã liên kết, link chat đã lưu — **không** chứa token, cookie hay phiên đăng nhập.
- Đổi tên, ghim (pin) lên đầu danh sách, bỏ khỏi danh sách. Chỉ khi bạn **gõ đúng tên dự án để xác nhận** mới có tùy chọn xóa source trên đĩa.
- Nhiều **profile** Claude: thêm/đổi tên/xóa profile, mỗi profile có thư mục dữ liệu WebView2 **riêng biệt** (`webview-profiles/<profile_id>/`) nên các tài khoản Claude không dùng chung cookie/phiên.
- Nhiều dự án dùng chung một profile; một dự án có thể liên kết nhiều profile và chuyển qua lại để dùng các tài khoản Claude khác nhau. Link chat được lưu **theo từng cặp dự án + profile**.

### Studio (bên trái)

- **Cây file** có lọc nhanh, tạo file/thư mục mới, đánh dấu file đang sửa (chấm cam).
- **Trình soạn thảo Monaco** đi kèm cục bộ (không tải từ CDN): nhiều tab, tô màu cú pháp, lưu bằng `Ctrl+S`, phát hiện file bị sửa bên ngoài (cảnh báo xung đột, cho phép tải lại hoặc ghi đè).
- **Tìm kiếm trong dự án**: tìm theo chuỗi, tùy chọn phân biệt hoa/thường, nhảy tới đúng dòng.
- **Xem diff**: diff thay đổi Git của file và diff trước khi áp dụng file từ Claude.
- **Terminal** PowerShell thật (PTY) ngay trong dự án, giữ phiên khi ẩn/hiện dock.
- **Bảng Git**: trạng thái, branch, ahead/behind, init, commit (kể cả commit toàn bộ), pull, push, tạo/chuyển branch, xem diff file.
- **Mốc “đã gửi Claude”**: đánh dấu file/dự án đã sao chép hoặc gửi cho Claude để cảnh báo khi file trong source bị thay đổi giữa lúc gửi và lúc áp dụng kết quả.

### Khung Claude (bên phải)

- WebView2 hiển thị `claude.ai` thật, **không** nhúng trình duyệt khác, **không** mở Chrome/Edge bên ngoài.
- Khung Claude là một cửa sổ WebView2 con được gắn khít vào vùng nội dung bên phải (cùng tiến trình, cùng app), tự định vị lại khi đổi kích thước, kéo splitter hoặc thu gọn studio. Khi một hộp thoại đang mở, cửa sổ Claude tạm ẩn để không che nội dung hộp thoại và hiện lại khi đóng.
- Nút điều hướng: **Ghim chat gốc**, **Chat mới**, **Tải lại**. Link `claude.ai/chat/<id>` đầu tiên được tự lưu làm chat gốc cho cặp dự án + profile và chỉ đổi khi bạn bấm ghim.

### Tải file về & xem lại

- File Claude tải về được lưu **tự động** (không hiện hộp thoại Save) vào thư mục riêng của từng dự án; tên trùng không bao giờ ghi đè (thêm timestamp).
- Có thể đổi thư mục lưu gốc trong Cài đặt (không bao giờ được nằm trong source dự án).
- **Lịch sử tải xuống** cho phép mở lại, xem lại, áp dụng hoặc **hoàn tác** bất cứ lúc nào.
- Kéo thả file ZIP hoặc file rời từ Windows vào cửa sổ ứng dụng để đưa vào quy trình xem lại.
- Quy trình xem lại chi tiết, có xem trước diff từng file; chỉ ghi vào source khi bấm **Áp dụng**; luôn tạo bản sao lưu trước khi ghi để hoàn tác.

### Git & GitHub

- Đăng nhập bằng **fine-grained personal access token (PAT)**, lưu trong **Windows Credential Manager** (không lưu trong file cấu hình).
- Hỗ trợ nhiều tài khoản GitHub và chuyển tài khoản đang dùng.
- Tạo repository mới (private/public) rồi tự commit và push source lên đó; hoặc liên kết repository đã có; hoặc clone repository về dự án.
- Trạng thái publish hiển thị đúng các chuỗi:
  - `Clone repo về project`
  - `Đang push source lên repo {tên repo}`
  - `Hoàn thành`
  - `Thất bại, bấm để push lại` (bấm để thử lại)
  - `Chưa thiết lập token tài khoản GitHub`
- Token chỉ được truyền cho Git qua `GIT_ASKPASS` tạm thời, không nằm trong đối số dòng lệnh, URL hay log.

### Giao diện

- Giao diện tối kiểu “AntiGravity”, tiếng Việt.
- Thanh dự án ngoài cùng bên trái; studio bên trái; Claude bên phải; thanh kéo chia tỉ lệ; ẩn/hiện riêng từng bên.
- Thanh trạng thái dưới cùng và nhật ký hoạt động.

---

## Mới trong 0.2.x

### Cấu trúc dự án
```
<Tên dự án>/
├── .claude-project.json   # "source_root": "source"
├── source/       # mã nguồn, Git nằm ở đây
├── build/        # bản đồng bộ của source, nơi chạy lệnh build
├── release/      # sản phẩm, mỗi lần build một thư mục theo thời gian
├── build-logs/   # log build, giữ 7 ngày
└── .cpd-trash/   # file đã xóa trong app, giữ 7 ngày
```
Dự án cũ được app đề nghị chuyển sang cấu trúc này (có xác nhận). Bản app cũ không mở được dự án đã chuyển.

### Build và Release
- Chuột phải vào `.bat`, `.cmd`, `.ps1`, `.py`, `.sh` hoặc `package.json` → **Run build** hoặc **Build sạch**. Nút **Build** chạy lại file bạn Run build gần nhất.
- Dự án Electron: app chạy thêm script đóng gói (`dist`, `make`, `package`…) nếu có.
- Tab **Nhật ký build** hiện 100 dòng cuối; **Copy log** chép file log đầy đủ. **Copy lỗi** chép mọi lỗi báo đỏ.
- Tab **Release**: cây theo từng lần build; mở, mở vị trí, xóa từng file hoặc cả thư mục.

### Cây file
- **Copy source**: nén mã nguồn (bỏ `.git`, cache, `.env`) và chép file zip vào clipboard.
- Kéo thả để di chuyển; `Ctrl+C` / `Ctrl+X` / `Ctrl+V`, `Delete`, `Ctrl+Z`, `Ctrl+Y` (khi đang chọn trong cây file).

### Git
- Push bị từ chối vì GitHub đi trước: app tự rebase; đụng nhau thì gộp và **ưu tiên bản trên máy** (không force push).
- Chuột phải nút **Push** → **Đồng bộ 1:1**: GitHub giống hệt source (trừ `.git` và file trong `.gitignore`).
- Tên/email commit theo tài khoản GitHub đang dùng, sửa được trong mục GitHub.
- Terminal trong app tự dùng token đó cho `github.com`. Lưu ý: script chạy trong Terminal đọc được token.

### Giao diện
- Mở app ở cửa sổ phóng to. Thông báo hiện ở giữa thanh tiêu đề.
- Ẩn/hiện Claude có hiệu ứng mờ dần; ẩn/hiện Studio chuyển ngay.
- **Cài đặt → Hồ sơ Claude**: danh sách thu gọn, sắp xếp theo tên, số dự án hoặc lần dùng gần nhất.

## Cài đặt

### Yêu cầu hệ thống

- Windows 10 (1809+) hoặc Windows 11, x64.
- **WebView2 Runtime** (Windows 11 đã có sẵn; Windows 10 có thể cài từ Microsoft). Bộ cài NSIS đã kèm `embedBootstrapper` nên sẽ tự cài nếu thiếu.
- Bộ cài `setup.exe` **đã kèm sẵn Git** (MinGit), không cần cài thêm. Bản `portable.exe` cần có `git` trong `PATH` nếu dùng Git/GitHub.

### Từ bản phát hành

1. Chạy `release/Claude-Project-Desk-0.2.7-beta.1-setup.exe`.
2. Bộ cài cài cho từng người dùng (`currentUser`, không cần quyền admin), tạo lối tắt Start Menu và đăng ký ứng dụng trong Windows (Add/Remove Programs).
3. Hoặc dùng bản portable `release/Claude-Project-Desk-0.2.7-beta.1-portable.exe` (không cần cài, vẫn dùng chung dữ liệu trong `%APPDATA%`).

Bản cài NSIS dùng ngôn ngữ trình cài đặt tiếng Anh; giao diện ứng dụng là tiếng Việt.

---

## Tự build từ mã nguồn

### Điều kiện

- Node.js 20+ và npm.
- Rust stable (MSVC): cài qua [rustup.rs](https://rustup.rs/).
- Visual Studio Build Tools 2022 với workload **Desktop development with C++** (MSVC + Windows SDK).
- (Tùy chọn) Python 3 + Pillow nếu muốn tạo lại bộ icon: `python -m pip install pillow`.

### Các lệnh

```powershell
npm install            # hoặc npm ci
npm run dev            # chạy thử giao diện web (không có backend Tauri)
npm test               # unit test frontend (vitest)
cargo test --manifest-path src-tauri/Cargo.toml   # unit test Rust
npm run tauri dev      # chạy app desktop ở chế độ phát triển
npm run tauri build    # build release + đóng gói installer NSIS
```

Trên PowerShell, nếu `cargo` chưa có trong `PATH`:

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
```

### Build nhanh bằng script

Nhấp đúp hoặc chạy:

```bat
build-setup.bat
```

Script kiểm tra Node/Rust, cài dependencies nếu cần, chạy test frontend + Rust, gọi `npm run tauri build`, rồi sao chép kết quả vào:

- `release\Claude-Project-Desk-0.2.7-beta.1-setup.exe`
- `release\Claude-Project-Desk-0.2.7-beta.1-portable.exe`

Sản phẩm gốc sau khi build nằm ở:

- `src-tauri\target\release\claude-project-desk.exe`
- `src-tauri\target\release\bundle\nsis\Claude Project Desk_0.2.7-beta.1_x64-setup.exe`

### CI (GitHub Actions)

Workflow [`.github/workflows/build-windows.yml`](.github/workflows/build-windows.yml) chạy trên `windows-latest`:

1. `npm ci`
2. `npm test`
3. `cargo test --manifest-path src-tauri/Cargo.toml --locked`
4. `npm run tauri build`
5. Sao chép installer + bản portable vào `release/` và upload artifact `claude-project-desk-windows`.
6. Mỗi lần push lên `main` (hoặc tag `v*`), tự tạo GitHub Release kèm hai file. Tag lấy theo version trong `Cargo.toml`; nếu trùng thì thêm số phía sau, tên file `.exe` cũng vậy.

### Tạo lại icon (tùy chọn)

```powershell
python -m pip install pillow
npm run icons
```

Script sinh `src-tauri/icons/*` (app icon, installer icon, ảnh NSIS) và `src/assets/icons/*` (bộ icon thành phần) cùng `src/assets/logo*.png`.

---

## Hướng dẫn sử dụng

### Bắt đầu nhanh

1. Chạy ứng dụng. Ở thanh dự án bên trái, bấm nút **+** để tạo dự án mới, nhận nuôi thư mục có sẵn, hoặc mở file `.claude-project.json`.
2. Tạo một **profile Claude** (ví dụ “Cá nhân”, “Công việc”). Mỗi profile có dữ liệu WebView2 riêng.
3. Khung Claude bên phải hiện trang đăng nhập `claude.ai`. Đăng nhập **thủ công** (xem lưu ý Google bên dưới).
4. Dùng studio bên trái để mở/sửa file, chạy terminal; dùng khung Claude bên phải để chat như bình thường.
5. Khi Claude tạo file và bạn bấm tải về trong khung Claude, ứng dụng tự lưu file vào thư mục dự án và mở màn hình **Xem lại** (hoặc báo file đang chờ trong **Lịch sử tải xuống** nếu đang mở hộp thoại khác).

### Mẹo dùng studio

- Nhấp file trong cây để mở tab; click đúp tiêu đề tab (hoặc nút ×) để đóng. Tab có thay đổi chưa lưu sẽ hỏi xác nhận.
- `Ctrl+S` lưu file đang mở. Nếu file đã bị sửa bên ngoài, banner xung đột cho phép **Tải lại** hoặc **Ghi đè**.
- Nút **Đã gửi Claude** (trong thanh tab) đánh dấu file/dự án đã sao chép hoặc gửi cho Claude. Khi áp dụng file từ Claude mà file đích đã đổi kể từ mốc này, ứng dụng cảnh báo.
- Trong **Git**, nhập thông điệp commit rồi bấm Commit (hoặc `Ctrl+Enter`); nút Pull/Push nằm cùng khu vực. Bấm vào file thay đổi để xem diff.

### Phím tắt

| Phím tắt | Tác dụng |
| --- | --- |
| `Ctrl+S` | Lưu file đang mở trong editor |
| `Ctrl+B` | Ẩn/hiện studio bên trái |
| `Ctrl+Shift+B` | Ẩn/hiện khung Claude bên phải |
| `` Ctrl+` `` (dấu huyền) | Ẩn/hiện dock dưới (Terminal / Nhật ký) |
| `Ctrl+Enter` | Commit trong bảng Git (khi ô thông điệp đang focus) |
| `Esc` | Đóng hộp thoại đang mở |
| Kéo thanh giữa | Đổi tỉ lệ Studio / Claude (nhấp đúp để chia đôi) |
| Kéo thanh ngang trên dock | Đổi chiều cao dock |

### Hồ sơ Claude & link chat

- Mỗi dự án lưu danh sách profile đã liên kết và profile đang dùng.
- Mở **Hồ sơ** (trên thanh trên cùng hoặc menu chuột phải dự án) để liên kết/bỏ liên kết profile, đổi profile đang dùng, hoặc tạo profile mới.
- Chat gốc được lưu riêng cho cặp dự án + profile; lần sau mở lại sẽ vào đúng chat. Mở chat khác không ghi đè, muốn đổi thì bấm **ghim**. Nút **Chat mới** mở `claude.ai/new`.

### Thông báo & nhật ký

- Toast góc dưới phải tóm tắt kết quả thao tác; lỗi được giữ lâu hơn.
- Dock **Nhật ký** ghi lại các mốc: mở dự án, tải file, áp dụng/hoàn tác, commit/push, lỗi…

---

## Đăng nhập Claude bằng Google

> **Quan trọng:** Nút **“Continue with Google”** trên `claude.ai` có thể **bị chặn hoặc thất bại** trong cửa sổ nhúng WebView2 (Google thường từ chối đăng nhập OAuth trong trình duyệt nhúng / webview không đủ điều kiện bảo mật).

**Cách xử lý:** hãy đăng nhập bằng **email** thay vì Google:

1. Trên trang đăng nhập `claude.ai`, chọn đăng nhập bằng **email** (ô nhập email / “Continue with email”).
2. Nhập địa chỉ email của tài khoản Claude và làm theo hướng dẫn (mã xác nhận gửi qua email hoặc mật khẩu nếu bạn đã tạo mật khẩu).
3. Nếu tài khoản của bạn trước đây chỉ từng dùng Google, hãy dùng chức năng **quên mật khẩu / đăng nhập bằng email** của Claude để nhận liên kết đặt hoặc khôi phục mật khẩu, rồi đăng nhập bằng email + mật khẩu.

Ứng dụng **không** đọc, lưu hay chuyển tiếp email, mật khẩu, mã xác nhận hay cookie đăng nhập của bạn. Toàn bộ quá trình đăng nhập diễn ra trong WebView2 và dữ liệu phiên chỉ nằm trong thư mục profile cục bộ trên máy bạn.

Nếu vẫn gặp khó khăn với đăng nhập Google, bạn có thể đăng nhập `claude.ai` bằng trình duyệt bên ngoài để quản lý tài khoản trước, nhưng khung Claude trong ứng dụng vẫn cần đăng nhập bằng email.

---

## Tải file về → xem lại → áp dụng → hoàn tác

### File được lưu ở đâu?

Mặc định: `%APPDATA%\com.claudeprojectdesk.app\downloads\<project_id>\`.

- Bạn có thể đổi **thư mục lưu gốc** trong **Cài đặt**. Ứng dụng từ chối thư mục nằm bên trong source của bất kỳ dự án nào.
- Tên file trùng được thêm hậu tố timestamp (`ten-file-20261227-143015.zip`), **không bao giờ ghi đè**.
- Dự án được ghi nhận ngay khi bắt đầu tải, nên nếu bạn chuyển sang dự án khác giữa chừng, file vẫn về đúng thư mục dự án ban đầu.

### Màn hình “Xem lại file từ Claude”

Khi bấm tải file trong khung Claude (hoặc kéo thả file vào ứng dụng), ứng dụng **chưa ghi gì vào source** cho tới khi bạn bấm **Áp dụng**.

- **ZIP**: ứng dụng giải nén và khớp từng file theo đường dẫn tương đối; tự động bỏ thư mục gốc đơn lẻ thừa (ví dụ mọi file đều nằm trong `project-main/`). Mỗi file được đánh dấu **Mới**, **Đã sửa**, **Không đổi** hoặc **Bị chặn**.
- **File rời** (.tsx, .css, .md, …): khớp theo tên file trong dự án. Nếu có nhiều file trùng tên hoặc không tìm thấy, bạn chọn đường dẫn đích trong danh sách gợi ý hoặc nhập đường dẫn tương đối mới.
- **Không bao giờ xóa** file nào trong source chỉ vì file đó không có trong ZIP.
- Xem trước **diff** (hoặc thông báo nếu là file nhị phân/quá lớn) trước khi quyết định.
- Cảnh báo **đã đổi từ lần gửi Claude** nếu file đích đã thay đổi kể từ mốc bạn đánh dấu.
- Chỉ các file bạn tick chọn và có đích hợp lệ mới được ghi. Đường dẫn nguy hiểm (thoát khỏi thư mục dự án, vào `.git`, ổ đĩa tuyệt đối…) bị chặn; ZIP vượt giới hạn kích thước/số file bị từ chối.

### Áp dụng & hoàn tác

- Trước khi ghi, ứng dụng sao lưu các file bị ghi đè vào `%APPDATA%\com.claudeprojectdesk.app\backups\<project_id>\<backup_id>\`.
- Sau khi áp dụng thành công, bạn có thể bấm **Hoàn tác áp dụng** ngay trên màn hình kết quả, hoặc mở **Lịch sử tải xuống** và bấm **Hoàn tác** trên bản ghi tương ứng.
- Hoàn tác khôi phục file cũ và xóa các file mới đã thêm bởi lần áp dụng đó. Nếu file đích đã bị sửa tiếp sau khi áp dụng, ứng dụng hỏi xác nhận trước khi ghi đè khi hoàn tác.
- File tải về nhưng chưa áp dụng vẫn nằm trong **Lịch sử tải xuống** để mở lại bất cứ lúc nào.

### Kéo thả file

Kéo file ZIP hoặc file rời từ Windows thả vào cửa sổ ứng dụng khi đang mở một dự án. File được sao chép vào thư mục lịch sử của dự án và mở màn hình xem lại (nếu thả nhiều file, chúng được thêm vào lịch sử để bạn xem lần lượt).

---

## Git & GitHub

### Token GitHub (fine-grained PAT)

1. Mở **GitHub** trên thanh trên cùng → tab **Tài khoản**.
2. Bấm liên kết tạo token (trang `github.com/settings/personal-access-tokens/new`).
3. Chọn quyền tối thiểu:
   - **Repository access**: chỉ các repo bạn cần (hoặc tất cả).
   - **Repository permissions**: `Contents` (Read and write), `Administration` (Read and write — cần để tạo repo), `Metadata` (Read-only tự động).
4. Dán token vào ô và bấm thêm tài khoản. Ứng dụng kiểm tra token với GitHub, lưu token vào **Windows Credential Manager** (service `claude-project-desk`, mục `github-token:<account_id>`) và chỉ lưu tên/username/id tài khoản trong file cấu hình.

Nhiều tài khoản được hỗ trợ: chuyển tài khoản đang dùng trong tab **Tài khoản**; xóa tài khoản sẽ xóa token khỏi Credential Manager.

### Tạo repo mới & push source

Trong tab **Repository**: nhập tên repo, chọn private/public, mô tả (tùy chọn) → **Tạo repo & push**. Ứng dụng sẽ:

1. Tạo repository trên GitHub bằng tài khoản đang dùng.
2. Khởi tạo Git cho dự án nếu chưa có.
3. Commit toàn bộ source (hoặc commit cập nhật nếu bạn đã có commit trước đó).
4. Push lên repo vừa tạo.

### Liên kết repo đã có

Dán URL dạng `https://github.com/<chủ>/<tên-repo>.git` (không chứa user/password/query/fragment) vào ô liên kết repo → **Liên kết & push**. Remote `origin` được đặt lại và push thực hiện theo quy trình trên.

### Clone repo về dự án

Chọn repo trong danh sách → **Clone về dự án**. Repo chỉ được clone vào dự án đang trống (ngoài `.claude-project.json`). Sau khi clone, file dự án được giữ lại và không bị commit nhầm.

### Trạng thái publish

| Trạng thái hiển thị | Khi nào |
| --- | --- |
| `Clone repo về project` | Đang clone repository |
| `Đang push source lên repo {name}` | Đang commit/push (hoặc đang tạo repo trước bước push) |
| `Hoàn thành` | Push thành công cho dự án đang mở |
| `Thất bại, bấm để push lại` | Push lỗi — bấm vào banner/nút để thử lại |
| `Chưa thiết lập token tài khoản GitHub` | Push nhưng chưa có tài khoản GitHub đang dùng |

### Xác thực Git an toàn

- Token không bao giờ được đưa vào URL remote, đối số dòng lệnh hoặc file log.
- Ứng dụng tạo `bin/git-askpass.cmd` trong thư mục dữ liệu và dùng biến môi trường `GIT_ASKPASS`, `GIT_ASKPASS_REQUIRE=force`, `GIT_TERMINAL_PROMPT=0`; `credential.helper` bị vô hiệu hóa cho lệnh Git do app chạy.
- Nếu chưa có commit nào, commit đầu tiên dùng tên/email từ tài khoản GitHub đang dùng nếu Git chưa cấu hình `user.name`/`user.email`.

---

## Dữ liệu lưu trên máy & mô hình bảo mật

Thư mục dữ liệu: `%APPDATA%\com.claudeprojectdesk.app\` (mở nhanh bằng nút sao chép đường dẫn trong **Cài đặt**).

| Thành phần | Nội dung |
| --- | --- |
| `library.json` | Danh sách dự án, dự án đang mở |
| `profiles.json` | Hồ sơ Claude (tên, thư mục dữ liệu WebView2) |
| `settings.json` | Tùy chọn (thư mục tải xuống gốc) |
| `github_accounts.json` | Tài khoản GitHub (username/id — **không có token**) |
| `download-history.json` | Lịch sử tải xuống |
| `baselines.json` | Mốc “đã gửi Claude” (hash file) |
| `downloads/` | File tải về (mặc định) |
| `webview-profiles/<profile_id>/` | Dữ liệu WebView2 riêng của từng profile Claude (cookie, phiên đăng nhập) |
| `backups/` | Bản sao lưu trước khi áp dụng để hoàn tác |
| `staging/`, `tmp/`, `bin/` | Thư mục tạm, script `git-askpass.cmd` |

### File dự án `.claude-project.json`

Nằm trong thư mục gốc của source dự án. Ví dụ:

```json
{
  "format": "claude-project-desk",
  "version": 1,
  "id": "3f1c…",
  "name": "My App",
  "description": "",
  "source_root": ".",
  "pinned": false,
  "created_at": "2026-12-27T09:00:00Z",
  "updated_at": "2026-12-27T09:30:00Z",
  "profiles": [
    {
      "id": "9a2b…",
      "name": "Cá nhân",
      "chat_url": "https://claude.ai/chat/…"
    }
  ]
}
```

- Chỉ chứa đường dẫn **tương đối** và link chat; **không** chứa token, cookie hay phiên đăng nhập. `profiles[].id` chỉ là mã tham chiếu tới hồ sơ cục bộ trên từng máy (hồ sơ chưa có trên máy mới sẽ hiện nút để tạo/liên kết). Có thể mang file sang máy khác và mở lại bằng chức năng **Mở file dự án**.
- File được ẩn khỏi Git bằng `.git/info/exclude` (không sửa `.gitignore` của bạn) và bị bỏ qua khi trích xuất ZIP/áp dụng.

### Nguyên tắc bảo mật

- **Không** tự động hóa `claude.ai`: không bot, không Selenium/Playwright, không chèn JavaScript vào trang, không gọi API nội bộ của Claude.
- **Không** đọc/ghi/export mật khẩu, cookie, mã xác thực hay phiên đăng nhập. Cookie phiên chỉ do WebView2 tự quản lý trong thư mục profile riêng.
- Cửa sổ Claude **không** nằm trong danh sách capabilities của Tauri → trang `claude.ai` không có quyền gọi các lệnh IPC của ứng dụng.
- **Không** tải script/CSS từ CDN; Monaco được đóng gói cục bộ; CSP nghiêm ngặt trong `tauri.conf.json`.
- ZIP được giải nén thủ công qua lớp kiểm tra: chặn đường dẫn `..`/tuyệt đối, bỏ qua `.git`, giới hạn số lượng và kích thước file.
- Đường dẫn ghi file qua IPC đều được kiểm tra không thoát khỏi thư mục dự án và không ghi vào `.git`.
- Token GitHub chỉ nằm trong Windows Credential Manager (mã hóa theo tài khoản Windows). Log và thông báo lỗi từ tiến trình Git được lọc để không lộ token.

---

## Giới hạn đã biết

- **Chỉ hỗ trợ Windows x64.** Chưa có bản macOS/Linux.
- Giao diện và thông báo bằng tiếng Việt; trình cài đặt NSIS dùng tiếng Anh.
- Cửa sổ Claude là một cửa sổ WebView2 con gắn lên khung (không phải webview lồng bên trong DOM). Vì vậy khi mở hộp thoại, cửa sổ Claude tạm ẩn; khi cửa sổ chính bị che hoàn toàn bởi cửa sổ khác, phần Claude có thể cần một lần thao tác lấy nét lại. Không hỗ trợ chia sẻ cửa sổ Claude ra màn hình khác.
- **Đăng nhập Google trên `claude.ai` có thể không hoạt động trong WebView2** — hãy dùng đăng nhập bằng email (xem phần trên). Các nhà cung cấp OAuth khác cũng có thể bị chặn tương tự.
- Chính sách/anti-bot của `claude.ai` có thể thay đổi; ứng dụng chỉ là trình duyệt nhúng để bạn tự sử dụng, không cam kết vượt qua bất kỳ hạn chế nào và không nên dùng để spam hay tự động hóa.
- Kiểm tra khớp file: ZIP khớp theo đường dẫn tương đối; file rời khớp theo tên file (có thể cần bạn chọn đích thủ công nếu trùng tên). Ứng dụng không tự động xóa file không có trong ZIP.
- Xem trước diff chỉ áp dụng cho file văn bản ở kích thước hợp lý; file nhị phân/quá lớn vẫn áp dụng được nhưng không có diff.
- Git/GitHub yêu cầu `git` có trong `PATH`. Chỉ hỗ trợ HTTPS + PAT; chưa hỗ trợ SSH key, GPG signing, rebase tương tác, submodule.
- Khi xung đột merge xảy ra, ứng dụng báo số file xung đột nhưng không có trình giải quyết xung đột chuyên dụng — hãy xử lý bằng terminal.
- Token GitHub cần quyền phù hợp; việc tạo repo yêu cầu quyền Administration (fine-grained) hoặc `repo` (classic token). Ứng dụng không hỗ trợ đăng nhập OAuth qua trình duyệt cho GitHub.
- Không đồng bộ nhiều máy; dữ liệu local theo từng máy. Chỉ file `.claude-project.json` được thiết kế để mang sang máy khác.
- Bản build chưa ký số (unsigned), Windows SmartScreen có thể hiện cảnh báo khi chạy installer.
- Terminal dùng PowerShell mặc định trên Windows; chưa có bảng chọn shell (cmd, WSL, Git Bash…).

---

## Kiểm thử

```powershell
# Frontend (vitest, môi trường node) — kiểm tra nhãn trạng thái publish, xử lý đường dẫn,
# slug tên repo, tiện ích lỗi/xung đột, v.v.
npm test

# Backend Rust (unit test cho đường dẫn, file dự án, profile, tải xuống,
# giải nén ZIP an toàn, review/apply/undo, Git/GitHub logic thuần, Claude state…)
cargo test --manifest-path src-tauri/Cargo.toml
```

Hiện có **70 test Rust** và **18 test frontend** (vitest) — gồm kiểm tra selector Zustand ổn định (tránh vòng lặp render). Bộ test Rust bao phủ các phần quan trọng: đường dẫn dự án, cấu trúc `.claude-project.json`, liên kết profile, lập kế hoạch tải xuống (tên trùng → timestamp, không nằm trong source), kiểm tra ZIP (path traversal, `.git`, giới hạn), kế hoạch xem lại/áp dụng/hoàn tác, kiểm tra URL GitHub, trạng thái publish và logic cửa sổ Claude (state, không phụ thuộc GUI).

Build đầy đủ trước khi phát hành:

```powershell
npm run build
cargo check --manifest-path src-tauri/Cargo.toml
npm run tauri build
```

---

## Cấu trúc dự án

```text
.
├─ .github/workflows/build-windows.yml   # CI: test + build + artifact/release
├─ build-setup.bat                       # Build nhanh installer trên Windows
├─ index.html
├─ package.json / package-lock.json
├─ vite.config.ts / tsconfig*.json       # Vite + Vitest
├─ scripts/generate-icons.py             # Sinh app icon + component icons (Pillow)
├─ src/                                  # Frontend React + TypeScript
│  ├─ App.tsx                            # Bố cục, sự kiện Tauri, đồng bộ cửa sổ Claude
│  ├─ store.ts                           # Zustand store + selectors + publish pipeline
│  ├─ api.ts / types.ts / utils.ts       # Cầu nối IPC, kiểu dữ liệu, tiện ích
│  ├─ monaco.ts                          # Monaco cục bộ + theme desk-dark
│  ├─ undo.ts                            # Hoàn tác áp dụng (xử lý xung đột)
│  ├─ styles.css                         # Giao diện tối
│  ├─ logic.test.ts                      # Unit test frontend
│  ├─ assets/                            # Logo + bộ icon thành phần
│  ├─ components/                        # ProjectRail, TopBar, FileTree, SearchPanel,
│  │                                     # GitPanel, EditorArea, BottomDock, StudioPane,
│  │                                     # ClaudePane, StatusBar, Modal, Toasts
│  └─ modals/                            # Project, Profiles, Settings, GitHub, History,
│                                        # Review, Confirm
└─ src-tauri/                            # Backend Rust (Tauri v2)
   ├─ Cargo.toml / tauri.conf.json
   ├─ capabilities/default.json          # Chỉ cửa sổ "main" có quyền IPC
   ├─ icons/                             # Icon app, installer, NSIS bitmaps, components/
   └─ src/
      ├─ main.rs / lib.rs                # Khởi động + đăng ký lệnh Tauri
      ├─ state.rs                        # AppState, bootstrap, project CRUD
      ├─ project.rs / profiles.rs        # File dự án, profiles
      ├─ paths.rs / util.rs / fsops.rs   # Kiểm tra đường dẫn, ghi atomic, cây file, tìm kiếm
      ├─ settings.rs                     # Cài đặt + thư mục tải xuống
      ├─ download.rs                     # Tải về, ZIP, review/apply/undo
      ├─ github.rs                       # PAT + GitHub API
      ├─ git.rs                          # Lệnh Git + askpass
      ├─ claude.rs                       # Cửa sổ WebView2 Claude (sync, downloads, events)
      └─ terminal.rs                     # PTY PowerShell
```

---

## Xử lý sự cố

| Triệu chứng | Cách xử lý |
| --- | --- |
| Khung Claude trắng hoặc không hiện | Kiểm tra WebView2 Runtime; thử ẩn/hiện Claude (`Ctrl+Shift+B`) hoặc tải lại. Đảm bảo dự án đã liên kết một profile hợp lệ. |
| Không đăng nhập được bằng Google | Dùng đăng nhập bằng email (xem [Đăng nhập Claude bằng Google](#đăng-nhập-claude-bằng-google)). |
| `Chưa thiết lập token tài khoản GitHub` | Mở **GitHub → Tài khoản**, thêm PAT hoặc chọn tài khoản đang dùng. |
| Push thất bại | Bấm banner **Thất bại, bấm để push lại**. Kiểm tra token còn quyền `Contents: write`, repo tồn tại, mạng ổn định. |
| `git` không được nhận | Cài Git for Windows và bật tùy chọn thêm vào `PATH`, sau đó khởi động lại ứng dụng. |
| Không tạo được repo tư nhân | PAT fine-grained cần quyền `Administration: Read and write` (hoặc dùng classic token có scope `repo`). |
| File tải về không thấy | Mở **Lịch sử tải xuống** trên thanh trên cùng; kiểm tra thư mục lưu trong **Cài đặt**. |
| Áp dụng báo “Bị chặn” | Đích nằm ngoài dự án, vào `.git`, hoặc trùng đích với file khác trong cùng ZIP. Chọn đích khác hoặc bỏ chọn file đó. |
| Ứng dụng báo xung đột khi lưu/hoàn tác | File đã đổi bên ngoài kể từ lúc mở/áp dụng. Chọn **Tải lại** hoặc **Ghi đè** (lưu), **Vẫn hoàn tác** (hoàn tác). |
| Build lỗi vì thiếu linker MSVC | Cài Visual Studio Build Tools với workload “Desktop development with C++” rồi mở terminal mới. |
| SmartScreen cảnh báo khi cài | Bản build chưa ký số; chọn **More info → Run anyway** nếu bạn tin nguồn file. |

---

## Đóng góp & giấy phép

- Mã nguồn mở theo giấy phép **MIT** (xem [`LICENSE`](LICENSE)).
- Trước khi gửi PR, hãy chạy `npm test`, `cargo test --manifest-path src-tauri/Cargo.toml` và `npm run build`.
- Không gửi kèm dữ liệu cá nhân, token, cookie hay file tải xuống trong commit/issue. `.gitignore` đã loại trừ `.claude-project.json`, file `.env`, log và thư mục build.

Claude Project Desk không liên kết với Anthropic hay GitHub. “Claude” là nhãn hiệu của Anthropic; ứng dụng chỉ hiển thị trang `claude.ai` chính thức trong WebView2 để người dùng tự sử dụng.
