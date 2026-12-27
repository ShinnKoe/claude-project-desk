use crate::state::{AppState, GithubAccount, GithubStore};
use crate::util::{new_id, now_iso, AppResult};
use reqwest::Method;
use serde::Serialize;
use serde_json::{json, Value};

pub const GITHUB_API: &str = "https://api.github.com";
pub const KEYRING_SERVICE: &str = "claude-project-desk";
pub const NO_GITHUB_TOKEN: &str = "Chưa thiết lập token tài khoản GitHub";

#[derive(Clone, Debug, Serialize)]
pub struct RepoInfo {
    pub id: u64,
    pub name: String,
    pub full_name: String,
    pub owner: String,
    pub private: bool,
    pub clone_url: String,
    pub html_url: String,
    pub default_branch: String,
    pub description: Option<String>,
    pub updated_at: Option<String>,
}

fn api_error_message(status: u16, message: &str) -> String {
    let trimmed = message.trim();
    match status {
        401 => "Token GitHub không hợp lệ hoặc đã hết hạn. Hãy tạo fine-grained token mới và thêm lại tài khoản.".to_string(),
        403 => {
            let lower = trimmed.to_lowercase();
            if lower.contains("rate limit") {
                "GitHub API đang giới hạn tần suất (rate limit). Hãy thử lại sau ít phút.".to_string()
            } else if lower.contains("resource not accessible") || lower.contains("forbidden") {
                "Token GitHub thiếu quyền cho thao tác này. Kiểm tra Repository access và các quyền Contents, Metadata, Administration trong fine-grained token.".to_string()
            } else if trimmed.is_empty() {
                "GitHub từ chối thao tác (403 Forbidden). Hãy kiểm tra quyền của token.".to_string()
            } else {
                format!("GitHub từ chối thao tác: {}", trimmed)
            }
        }
        404 => "Không tìm thấy tài nguyên trên GitHub (hoặc token không có quyền truy cập repo này).".to_string(),
        422 => {
            let lower = trimmed.to_lowercase();
            if lower.contains("name already exists") {
                "Tên repo đã tồn tại trên tài khoản GitHub này. Hãy chọn tên khác.".to_string()
            } else if trimmed.is_empty() {
                "GitHub không chấp nhận dữ liệu gửi lên (422).".to_string()
            } else {
                format!("GitHub không chấp nhận dữ liệu gửi lên: {}", trimmed)
            }
        }
        _ => {
            if trimmed.is_empty() {
                format!("GitHub API trả về lỗi HTTP {}.", status)
            } else {
                format!("GitHub API lỗi ({}): {}", status, trimmed)
            }
        }
    }
}

fn parse_repo(value: &Value) -> AppResult<RepoInfo> {
    let id = value
        .get("id")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| "Phản hồi repo của GitHub thiếu id.".to_string())?;
    let full_name = value
        .get("full_name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Phản hồi repo của GitHub thiếu full_name.".to_string())?
        .to_string();
    let name = value
        .get("name")
        .and_then(|v| v.as_str())
        .map(String::from)
        .unwrap_or_else(|| full_name.rsplit('/').next().unwrap_or(&full_name).to_string());
    let owner = value
        .get("owner")
        .and_then(|o| o.get("login"))
        .and_then(|v| v.as_str())
        .map(String::from)
        .unwrap_or_else(|| full_name.split('/').next().unwrap_or("").to_string());
    let clone_url = value
        .get("clone_url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Phản hồi repo của GitHub thiếu clone_url.".to_string())?
        .to_string();
    if !clone_url.starts_with("https://") {
        return Err("GitHub trả về clone_url không phải HTTPS.".into());
    }
    Ok(RepoInfo {
        id,
        name,
        full_name,
        owner,
        private: value.get("private").and_then(|v| v.as_bool()).unwrap_or(false),
        html_url: value
            .get("html_url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        clone_url,
        default_branch: value
            .get("default_branch")
            .and_then(|v| v.as_str())
            .unwrap_or("main")
            .to_string(),
        description: value
            .get("description")
            .and_then(|v| v.as_str())
            .map(String::from),
        updated_at: value
            .get("updated_at")
            .and_then(|v| v.as_str())
            .map(String::from),
    })
}

pub fn validate_repo_name(name: &str) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Tên repo không được để trống.".into());
    }
    if name.len() > 100 {
        return Err("Tên repo quá dài (tối đa 100 ký tự).".into());
    }
    if name == "." || name == ".." {
        return Err("Tên repo không hợp lệ.".into());
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err("Tên repo chỉ được chứa chữ, số, '-', '_' và '.'.".into());
    }
    Ok(name.to_string())
}

impl AppState {
    fn keyring_entry(&self, account_id: &str) -> AppResult<keyring::Entry> {
        keyring::Entry::new(KEYRING_SERVICE, &format!("github-token:{}", account_id))
            .map_err(|e| format!("Không truy cập được Windows Credential Manager: {}", e))
    }

    pub fn store_github_token(&self, account_id: &str, token: &str) -> AppResult<()> {
        let entry = self.keyring_entry(account_id)?;
        entry
            .set_password(token)
            .map_err(|e| format!("Không lưu được token vào Windows Credential Manager: {}", e))
    }

    /// Token chỉ được đọc từ Windows Credential Manager, không bao giờ nằm trong file JSON.
    pub fn github_token_for(&self, account_id: &str) -> AppResult<String> {
        let entry = self.keyring_entry(account_id)?;
        match entry.get_password() {
            Ok(token) if !token.trim().is_empty() => Ok(token),
            Ok(_) => Err(NO_GITHUB_TOKEN.to_string()),
            Err(keyring::Error::NoEntry) => Err(NO_GITHUB_TOKEN.to_string()),
            Err(e) => Err(format!(
                "Không đọc được token từ Windows Credential Manager: {}",
                e
            )),
        }
    }

    pub fn active_github_token(&self) -> AppResult<String> {
        let account_id = {
            let inner = self.lock_inner()?;
            inner.github.active_account_id.clone()
        };
        let Some(account_id) = account_id else {
            return Err(NO_GITHUB_TOKEN.to_string());
        };
        self.github_token_for(&account_id)
            .map_err(|_| NO_GITHUB_TOKEN.to_string())
    }

    pub fn github_delete_token(&self, account_id: &str) -> AppResult<()> {
        let entry = self.keyring_entry(account_id)?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(format!("Không xóa được token khỏi Credential Manager: {}", e)),
        }
    }

    async fn gh_json(
        &self,
        token: &str,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> AppResult<Value> {
        let url = if path.starts_with("https://") {
            path.to_string()
        } else {
            format!("{}{}", GITHUB_API, path)
        };
        let mut request = self
            .http
            .request(method, &url)
            .header("Authorization", format!("Bearer {}", token))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .header(
                "User-Agent",
                format!("Claude-Project-Desk/{}", env!("CARGO_PKG_VERSION")),
            );
        if let Some(payload) = body {
            request = request.json(&payload);
        }
        let response = request.send().await.map_err(|e| {
            if e.is_timeout() {
                "GitHub API phản hồi quá chậm (timeout). Kiểm tra kết nối mạng rồi thử lại.".to_string()
            } else if e.is_connect() {
                "Không kết nối được tới api.github.com. Kiểm tra mạng, proxy hoặc tường lửa.".to_string()
            } else {
                format!("Lỗi kết nối GitHub API: {}", e)
            }
        })?;
        let status = response.status().as_u16();
        let text = response.text().await.unwrap_or_default();
        let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if (200..300).contains(&status) {
            return Ok(parsed);
        }
        let message = parsed
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        Err(api_error_message(status, &message))
    }

    pub async fn github_add_account(&self, token: &str) -> AppResult<GithubStore> {
        let token = token.trim().to_string();
        if token.is_empty() {
            return Err("Hãy nhập GitHub fine-grained personal access token.".into());
        }
        if token.chars().any(|c| c.is_whitespace()) {
            return Err("Token GitHub không được chứa khoảng trắng hay xuống dòng.".into());
        }
        let user = self.gh_json(&token, Method::GET, "/user", None).await?;
        let github_id = user
            .get("id")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| "Phản hồi /user của GitHub thiếu id.".to_string())?;
        let login = user
            .get("login")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "Phản hồi /user của GitHub thiếu login.".to_string())?
            .to_string();
        let name = user
            .get("name")
            .and_then(|v| v.as_str())
            .map(String::from);
        let avatar_url = user
            .get("avatar_url")
            .and_then(|v| v.as_str())
            .map(String::from);

        let mut inner = self.lock_inner()?;
        let account = match inner
            .github
            .accounts
            .iter()
            .find(|a| a.github_id == github_id)
            .cloned()
        {
            Some(mut existing) => {
                existing.login = login;
                existing.name = name;
                existing.avatar_url = avatar_url;
                existing
            }
            None => GithubAccount {
                id: new_id(),
                login,
                name,
                avatar_url,
                github_id,
                created_at: now_iso(),
                commit_name: None,
                commit_email: None,
            },
        };
        // Lưu token vào Credential Manager trước; nếu lỗi thì không đổi metadata.
        self.store_github_token(&account.id, &token)?;
        match inner
            .github
            .accounts
            .iter_mut()
            .find(|a| a.id == account.id)
        {
            Some(existing) => *existing = account.clone(),
            None => inner.github.accounts.push(account.clone()),
        }
        inner.github.active_account_id = Some(account.id.clone());
        inner.save_github(&self.app_data_dir)?;
        Ok(inner.github.clone())
    }

    /// Hỏi GitHub bằng token đã lưu, trả về (tên, email) để điền vào ô nhập.
    pub async fn github_fetch_identity(&self, account_id: &str) -> AppResult<(String, String)> {
        let token = self.github_token_for(account_id)?;
        let user = self.gh_json(&token, Method::GET, "/user", None).await?;
        let id = user.get("id").and_then(|v| v.as_u64());
        let login = user.get("login").and_then(|v| v.as_str());
        match (id, login) {
            (Some(id), Some(login)) => Ok((
                login.to_string(),
                format!("{}+{}@users.noreply.github.com", id, login),
            )),
            _ => Err("GitHub không trả về đủ thông tin tài khoản. Hãy nhập tay.".into()),
        }
    }

    /// Lưu tên/email commit (để trống = dùng mặc định theo tài khoản).
    pub fn github_set_identity(&self, account_id: &str, name: &str, email: &str) -> AppResult<GithubStore> {
        let (name, email) = (name.trim(), email.trim());
        if name.chars().chain(email.chars()).any(|c| c.is_control() || c == '<' || c == '>') {
            return Err("Tên/email không được chứa ký tự < > hoặc xuống dòng.".into());
        }
        if !email.is_empty() && !email.contains('@') {
            return Err("Email không hợp lệ.".into());
        }
        let mut inner = self.lock_inner()?;
        let account = inner
            .github
            .accounts
            .iter_mut()
            .find(|a| a.id == account_id)
            .ok_or_else(|| "Không tìm thấy tài khoản GitHub.".to_string())?;
        account.commit_name = Some(name.to_string()).filter(|v| !v.is_empty());
        account.commit_email = Some(email.to_string()).filter(|v| !v.is_empty());
        inner.save_github(&self.app_data_dir)?;
        Ok(inner.github.clone())
    }

    pub fn github_remove_account(&self, account_id: &str) -> AppResult<GithubStore> {
        let mut inner = self.lock_inner()?;
        let before = inner.github.accounts.len();
        inner.github.accounts.retain(|a| a.id != account_id);
        if inner.github.accounts.len() == before {
            return Err("Không tìm thấy tài khoản GitHub.".into());
        }
        if inner.github.active_account_id.as_deref() == Some(account_id) {
            inner.github.active_account_id = inner.github.accounts.first().map(|a| a.id.clone());
        }
        let _ = self.github_delete_token(account_id);
        inner.save_github(&self.app_data_dir)?;
        Ok(inner.github.clone())
    }

    pub fn github_set_active_account(&self, account_id: &str) -> AppResult<GithubStore> {
        let mut inner = self.lock_inner()?;
        if !inner.github.accounts.iter().any(|a| a.id == account_id) {
            return Err("Không tìm thấy tài khoản GitHub.".into());
        }
        inner.github.active_account_id = Some(account_id.to_string());
        inner.save_github(&self.app_data_dir)?;
        Ok(inner.github.clone())
    }

    pub async fn github_list_repos(&self) -> AppResult<Vec<RepoInfo>> {
        let token = self.active_github_token()?;
        let value = self
            .gh_json(
                &token,
                Method::GET,
                "/user/repos?per_page=100&sort=updated&affiliation=owner,collaborator,organization_member",
                None,
            )
            .await?;
        let array = value
            .as_array()
            .ok_or_else(|| "Phản hồi danh sách repo của GitHub không hợp lệ.".to_string())?;
        let mut repos = Vec::new();
        for item in array {
            if let Ok(repo) = parse_repo(item) {
                repos.push(repo);
            }
        }
        Ok(repos)
    }

    pub async fn github_create_repo(
        &self,
        name: &str,
        private: bool,
        description: &str,
    ) -> AppResult<RepoInfo> {
        let name = validate_repo_name(name)?;
        let token = self.active_github_token()?;
        let mut body = json!({
            "name": name,
            "private": private,
            "auto_init": false,
        });
        let desc = description.trim();
        if !desc.is_empty() {
            body["description"] = Value::String(desc.to_string());
        }
        let value = self
            .gh_json(&token, Method::POST, "/user/repos", Some(body))
            .await?;
        parse_repo(&value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_name_validation() {
        assert_eq!(validate_repo_name("  my-repo_1.0 ").unwrap(), "my-repo_1.0");
        assert!(validate_repo_name("").is_err());
        assert!(validate_repo_name("..").is_err());
        assert!(validate_repo_name("có dấu").is_err());
        assert!(validate_repo_name("a/b").is_err());
        assert!(validate_repo_name(&"a".repeat(101)).is_err());
    }

    #[test]
    fn api_errors_are_mapped_to_vietnamese_guidance() {
        assert!(api_error_message(401, "Bad credentials").contains("không hợp lệ"));
        assert!(api_error_message(403, "API rate limit exceeded").contains("rate limit"));
        assert!(api_error_message(403, "Resource not accessible by personal access token")
            .contains("thiếu quyền"));
        assert!(api_error_message(422, "Repository creation failed.: name already exists on this account")
            .contains("đã tồn tại"));
        let generic = api_error_message(500, "boom");
        assert!(generic.contains("500") && generic.contains("boom"));
    }

    #[test]
    fn parse_repo_requires_https_clone_url() {
        let value = json!({
            "id": 123u64,
            "name": "demo",
            "full_name": "octo/demo",
            "owner": { "login": "octo" },
            "private": true,
            "clone_url": "https://github.com/octo/demo.git",
            "html_url": "https://github.com/octo/demo",
            "default_branch": "main",
            "description": "Demo repo",
            "updated_at": "2026-01-01T00:00:00Z"
        });
        let repo = parse_repo(&value).unwrap();
        assert_eq!(repo.owner, "octo");
        assert_eq!(repo.full_name, "octo/demo");
        assert!(repo.private);
        assert_eq!(repo.clone_url, "https://github.com/octo/demo.git");

        let mut bad = value.clone();
        bad["clone_url"] = Value::String("http://insecure.example/repo.git".into());
        assert!(parse_repo(&bad).is_err());
    }
}
