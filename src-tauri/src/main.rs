// KR Advisory — mini-app de mise en ligne du thème WordPress.
// Toute la communication avec GitHub passe par ici (côté Rust) :
// le jeton GitHub reste dans le Trousseau macOS et n'est jamais exposé à l'interface.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use reqwest::Method;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

const OWNER: &str = "kokodnb";
const REPO: &str = "kr-advisory-theme";
const WORKFLOW: &str = "deploy.yml";
const BRANCH: &str = "main";
const PREVIEW_BRANCH: &str = "essai";
const PREVIEW_URL: &str = "http://kr-advisory.local/";
const KEYCHAIN_SERVICE: &str = "ch.kr-advisory.miseenligne";
const KEYCHAIN_ACCOUNT: &str = "github-token";

// ---------- Jeton GitHub (Trousseau macOS) ----------

fn keychain() -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT).map_err(|e| e.to_string())
}

fn read_token() -> Result<String, String> {
    keychain()?
        .get_password()
        .map_err(|_| "Aucun jeton GitHub enregistré.".to_string())
}

// ---------- Appels à l'API GitHub ----------

async fn github(method: Method, path: &str, body: Option<Value>, token: &str) -> Result<Value, String> {
    let url = format!("https://api.github.com/repos/{OWNER}/{REPO}{path}");
    let client = reqwest::Client::builder()
        .user_agent("KR-Advisory-Mise-en-ligne/1.0")
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let mut request = client
        .request(method, &url)
        .bearer_auth(token)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(b) = body {
        request = request.json(&b);
    }
    let response = request
        .send()
        .await
        .map_err(|_| "Impossible de joindre GitHub. Vérifiez la connexion Internet.".to_string())?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        let detail = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v["message"].as_str().map(String::from))
            .unwrap_or_default();
        let message = match status.as_u16() {
            401 => "Jeton GitHub refusé : il est expiré ou incorrect.".to_string(),
            403 | 404 => "Le jeton n'a pas les droits nécessaires sur le dépôt kr-advisory-theme.".to_string(),
            409 | 422 => format!("GitHub a refusé l'opération ({detail})."),
            _ => format!("Erreur GitHub {} ({detail}).", status.as_u16()),
        };
        return Err(message);
    }
    if text.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

async fn gh(method: Method, path: &str, body: Option<Value>) -> Result<Value, String> {
    let token = read_token()?;
    github(method, path, body, &token).await
}

// ---------- Commandes appelées par l'interface ----------

#[tauri::command]
fn has_token() -> bool {
    read_token().is_ok()
}

#[tauri::command]
async fn save_token(token: String) -> Result<(), String> {
    let token = token.trim().to_string();
    if token.len() < 20 {
        return Err("Ce jeton paraît incomplet.".into());
    }
    // On vérifie d'abord que le jeton ouvre bien le dépôt, puis on l'enregistre.
    github(Method::GET, "", None, &token).await?;
    keychain()?.set_password(&token).map_err(|e| e.to_string())
}

#[tauri::command]
fn forget_token() -> Result<(), String> {
    match keychain()?.delete_credential() {
        Ok(_) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

#[derive(Serialize)]
struct Run {
    id: u64,
    status: String,
    conclusion: Option<String>,
    event: String,
    title: String,
    created_at: String,
    updated_at: String,
    html_url: String,
    head_sha: String,
}

#[tauri::command]
async fn list_runs() -> Result<Vec<Run>, String> {
    let data = gh(
        Method::GET,
        &format!("/actions/workflows/{WORKFLOW}/runs?per_page=8&branch={BRANCH}"),
        None,
    )
    .await?;
    let runs = data["workflow_runs"].as_array().cloned().unwrap_or_default();
    Ok(runs
        .iter()
        .map(|r| Run {
            id: r["id"].as_u64().unwrap_or(0),
            status: r["status"].as_str().unwrap_or("").into(),
            conclusion: r["conclusion"].as_str().map(String::from),
            event: r["event"].as_str().unwrap_or("").into(),
            title: r["display_title"].as_str().unwrap_or("").into(),
            created_at: r["created_at"].as_str().unwrap_or("").into(),
            updated_at: r["updated_at"].as_str().unwrap_or("").into(),
            html_url: r["html_url"].as_str().unwrap_or("").into(),
            head_sha: r["head_sha"].as_str().unwrap_or("").into(),
        })
        .collect())
}

#[tauri::command]
async fn deploy_now() -> Result<(), String> {
    gh(
        Method::POST,
        &format!("/actions/workflows/{WORKFLOW}/dispatches"),
        Some(json!({ "ref": BRANCH })),
    )
    .await
    .map(|_| ())
}

#[derive(Serialize)]
struct Version {
    sha: String,
    short: String,
    message: String,
    date: String,
    author: String,
    html_url: String,
}

#[tauri::command]
async fn list_versions() -> Result<Vec<Version>, String> {
    let data = gh(Method::GET, &format!("/commits?sha={BRANCH}&per_page=25"), None).await?;
    let commits = data.as_array().cloned().unwrap_or_default();
    Ok(commits
        .iter()
        .map(|c| {
            let sha = c["sha"].as_str().unwrap_or("").to_string();
            Version {
                short: sha.chars().take(7).collect(),
                message: c["commit"]["message"]
                    .as_str()
                    .unwrap_or("")
                    .lines()
                    .next()
                    .unwrap_or("")
                    .to_string(),
                date: c["commit"]["committer"]["date"].as_str().unwrap_or("").into(),
                author: c["commit"]["author"]["name"].as_str().unwrap_or("").into(),
                html_url: c["html_url"].as_str().unwrap_or("").into(),
                sha,
            }
        })
        .collect())
}

/// Revient à une version précédente SANS effacer l'historique :
/// on crée une nouvelle version dont le contenu est celui de la version choisie.
/// GitHub la met ensuite en ligne automatiquement.
#[tauri::command]
async fn restore_version(sha: String) -> Result<String, String> {
    if sha.len() != 40 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Version invalide.".into());
    }
    let target = gh(Method::GET, &format!("/git/commits/{sha}"), None).await?;
    let tree = target["tree"]["sha"].as_str().ok_or("Version introuvable.")?.to_string();
    let date = target["committer"]["date"].as_str().unwrap_or("").to_string();
    let title = target["message"].as_str().unwrap_or("").lines().next().unwrap_or("").to_string();

    let head_ref = gh(Method::GET, &format!("/git/ref/heads/{BRANCH}"), None).await?;
    let head = head_ref["object"]["sha"].as_str().ok_or("Branche introuvable.")?.to_string();
    if head == sha {
        return Err("C'est déjà la version en ligne.".into());
    }

    let short: String = sha.chars().take(7).collect();
    let day = date.get(0..10).unwrap_or("");
    let message = format!(
        "Retour à la version du {day} ({short})\n\nVersion rétablie : « {title} »\nDepuis l'app KR Advisory."
    );
    let commit = gh(
        Method::POST,
        "/git/commits",
        Some(json!({ "message": message, "tree": tree, "parents": [head] })),
    )
    .await?;
    let new_sha = commit["sha"].as_str().ok_or("Création de la version impossible.")?.to_string();
    gh(
        Method::PATCH,
        &format!("/git/refs/heads/{BRANCH}"),
        Some(json!({ "sha": new_sha, "force": false })),
    )
    .await?;
    Ok(new_sha)
}

#[tauri::command]
fn notify(app: AppHandle, title: String, body: String) -> Result<(), String> {
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|e| e.to_string())
}

/// Ouvre uniquement des adresses connues (site, admin, GitHub).
#[tauri::command]
fn open_link(app: AppHandle, target: String) -> Result<(), String> {
    let url = match target.as_str() {
        "site" => "https://kr-advisory.ch/".to_string(),
        "admin" => "https://kr-advisory.ch/wp-admin/".to_string(),
        "github" => format!("https://github.com/{OWNER}/{REPO}"),
        "actions" => format!("https://github.com/{OWNER}/{REPO}/actions"),
        "token" => "https://github.com/settings/personal-access-tokens/new".to_string(),
        "preview" => PREVIEW_URL.to_string(),
        "local" => "https://localwp.com/".to_string(),
        other if other.starts_with(&format!("https://github.com/{OWNER}/{REPO}/")) => other.to_string(),
        _ => return Err("Lien non autorisé.".into()),
    };
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}


// ---------- Aperçu local (WordPress dans l'app « Local ») ----------

fn preview_dir() -> Result<std::path::PathBuf, String> {
    let home = std::env::var("HOME").map_err(|_| "Dossier personnel introuvable.".to_string())?;
    Ok(std::path::PathBuf::from(home)
        .join("Local Sites/kr-advisory/app/public/wp-content/themes/kr-advisory"))
}

#[derive(Serialize)]
struct Pending {
    message: String,
    date: String,
}

#[derive(Serialize)]
struct PreviewStatus {
    local_found: bool,
    local_path: String,
    local_sha: Option<String>,
    preview_sha: String,
    pending: Vec<Pending>,
}

#[tauri::command]
async fn preview_status() -> Result<PreviewStatus, String> {
    let dir = preview_dir()?;
    let themes = dir.parent().map(|p| p.exists()).unwrap_or(false);
    let local_sha = std::fs::read_to_string(dir.join(".apercu-version"))
        .ok()
        .map(|s| s.trim().to_string());
    let cmp = gh(Method::GET, &format!("/compare/{BRANCH}...{PREVIEW_BRANCH}"), None).await?;
    let commits = cmp["commits"].as_array().cloned().unwrap_or_default();
    let preview_sha = gh(Method::GET, &format!("/commits/{PREVIEW_BRANCH}"), None).await?["sha"]
        .as_str()
        .unwrap_or("")
        .to_string();
    Ok(PreviewStatus {
        local_found: themes,
        local_path: dir.to_string_lossy().into(),
        local_sha,
        preview_sha,
        pending: commits
            .iter()
            .rev()
            .map(|c| Pending {
                message: c["commit"]["message"].as_str().unwrap_or("").lines().next().unwrap_or("").into(),
                date: c["commit"]["committer"]["date"].as_str().unwrap_or("").into(),
            })
            .collect(),
    })
}

/// Télécharge la branche « essai » et la copie dans le WordPress local.
#[tauri::command]
async fn sync_preview() -> Result<String, String> {
    let dir = preview_dir()?;
    let themes = dir.parent().ok_or("Chemin invalide.")?.to_path_buf();
    if !themes.exists() {
        return Err("WordPress local introuvable : créez d'abord le site « kr-advisory » dans l'app Local.".into());
    }
    let token = read_token()?;
    let sha = github(Method::GET, &format!("/commits/{PREVIEW_BRANCH}"), None, &token).await?["sha"]
        .as_str()
        .unwrap_or("")
        .to_string();
    let client = reqwest::Client::builder()
        .user_agent("KR-Advisory-Mise-en-ligne/1.0")
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    let bytes = client
        .get(format!("https://api.github.com/repos/{OWNER}/{REPO}/zipball/{PREVIEW_BRANCH}"))
        .bearer_auth(&token)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "Téléchargement impossible.".to_string())?
        .error_for_status()
        .map_err(|e| format!("Téléchargement refusé ({e})."))?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;

    // Extraction dans un dossier temporaire, puis remplacement du thème local.
    let tmp = themes.join(".kr-advisory-apercu-tmp");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(path) = file.enclosed_name() else { continue };
        // L'archive GitHub commence par un dossier « kokodnb-kr-advisory-theme-<sha> » : on le retire.
        let rel: std::path::PathBuf = path.components().skip(1).collect();
        if rel.as_os_str().is_empty() || rel.starts_with(".github") {
            continue;
        }
        let out = tmp.join(&rel);
        if file.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut f = std::fs::File::create(&out).map_err(|e| e.to_string())?;
            std::io::copy(&mut file, &mut f).map_err(|e| e.to_string())?;
        }
    }
    std::fs::write(tmp.join(".apercu-version"), &sha).map_err(|e| e.to_string())?;
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("Impossible de remplacer l'ancien aperçu : {e}"))?;
    }
    std::fs::rename(&tmp, &dir).map_err(|e| e.to_string())?;
    Ok(sha)
}

/// Publie sur le vrai site : fusionne « essai » dans « main », ce qui lance la mise en ligne.
#[tauri::command]
async fn publish_preview() -> Result<bool, String> {
    let result = gh(
        Method::POST,
        "/merges",
        Some(json!({
            "base": BRANCH,
            "head": PREVIEW_BRANCH,
            "commit_message": "Publication des modifications validées en aperçu\n\nDepuis l'app KR Advisory."
        })),
    )
    .await?;
    // GitHub répond vide (204) quand il n'y a rien à publier.
    Ok(!result.is_null())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            has_token,
            save_token,
            forget_token,
            list_runs,
            deploy_now,
            list_versions,
            restore_version,
            notify,
            open_link,
            preview_status,
            sync_preview,
            publish_preview
        ])
        .run(tauri::generate_context!())
        .expect("Impossible de démarrer l'app KR Advisory");
}
