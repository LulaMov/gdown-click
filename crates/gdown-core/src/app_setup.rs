//! Primeira execução: deixa o app autossuficiente.
//!
//! O `.app` carrega um CPython standalone (`Contents/Resources/python`) e os wheels do gdown
//! (`Contents/Resources/wheels`). Este módulo cria o venv em `~/.local/share/gdown-click/venv`
//! e instala o gdown **offline**, a partir desses wheels; se o bundle não tiver o runtime (build
//! de desenvolvimento), cai para um `python3` do sistema e para o PyPI.
//!
//! Também registra o Native Messaging Host em Brave/Chrome (melhor esforço: escrever na pasta do
//! navegador pode esbarrar no TCC, e nesse caso só registra um aviso) — o download público
//! funciona sem extensão, então nada disso é fatal.

use serde::Serialize;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// ID fixo da extensão (derivado da `key` pública do manifest).
pub const DEFAULT_EXTENSION_ID: &str = "khhjlgempgpjlegjiinfjnodkknjodcd";
/// Nome do host registrado nos manifestos do Chromium.
pub const HOST_NAME: &str = "com.lulamov.gdownhost";
/// Versão pedida ao pip quando não há wheels no bundle.
const GDOWN_SPEC: &str = "gdown";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Checking,
    CreatingVenv,
    Installing,
    Verifying,
    Registering,
    Done,
}

impl Phase {
    pub fn as_str(&self) -> &'static str {
        match self {
            Phase::Checking => "checking",
            Phase::CreatingVenv => "creating-venv",
            Phase::Installing => "installing",
            Phase::Verifying => "verifying",
            Phase::Registering => "registering",
            Phase::Done => "done",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SetupReport {
    pub gdown: String,
    pub version: Option<String>,
    /// Manifestos do host que ficaram corretos.
    pub hosts: Vec<String>,
    /// Avisos que não impedem o download (ex.: TCC bloqueando a pasta do navegador).
    pub warnings: Vec<String>,
    pub installed_now: bool,
}

/// Onde o venv vive. Respeita `GDOWN_CLICK_VENV` e, para testes/demos, `GDOWN_CLICK_HOME`.
pub fn default_venv_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("GDOWN_CLICK_VENV") {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            return crate::config::expand_tilde_path(trimmed);
        }
    }
    if let Ok(home) = std::env::var("GDOWN_CLICK_HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return crate::config::expand_tilde_path(trimmed).join("venv");
        }
    }
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("~"));
    home.join(".local/share/gdown-click/venv")
}

pub fn venv_gdown(venv_dir: &Path) -> Option<PathBuf> {
    let candidate = venv_dir.join("bin/gdown");
    candidate.is_file().then_some(candidate)
}

fn venv_python(venv_dir: &Path) -> Option<PathBuf> {
    ["bin/python3", "bin/python"]
        .iter()
        .map(|p| venv_dir.join(p))
        .find(|p| p.is_file())
}

/// Primeiro caminho existente de uma lista de candidatos.
pub fn pick_existing(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|p| p.is_file()).cloned()
}

/// `python3` do bundle, se houver.
pub fn bundled_python(resources: &Path) -> Option<PathBuf> {
    [
        resources.join("python/bin/python3"),
        resources.join("python/bin/python"),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

/// Wheels do gdown empacotados no bundle.
pub fn bundled_wheels(resources: &Path) -> Option<PathBuf> {
    let dir = resources.join("wheels");
    wheels_present(&dir).then_some(dir)
}

/// Um diretório de wheels só serve se tiver pelo menos um `.whl`.
pub fn wheels_present(dir: &Path) -> bool {
    match fs::read_dir(dir) {
        Ok(entries) => entries.flatten().any(|e| is_wheel(&e.path())),
        Err(_) => false,
    }
}

fn is_wheel(path: &Path) -> bool {
    path.extension().map(|e| e == "whl").unwrap_or(false)
}

/// Interpretadores de fallback (só usados quando o bundle não trouxe o runtime).
fn system_pythons() -> Vec<PathBuf> {
    let mut out = vec![
        PathBuf::from("/opt/homebrew/bin/python3"),
        PathBuf::from("/usr/local/bin/python3"),
        PathBuf::from("/usr/bin/python3"),
    ];
    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(':') {
            let candidate = Path::new(dir).join("python3");
            if candidate.is_file() && !out.contains(&candidate) {
                out.push(candidate);
            }
        }
    }
    out
}

/// Menor versão menor aceita: o gdown 6.x pede 3.8+, mas venv/ensurepip ficam confortáveis em 3.9.
const MIN_MINOR: u32 = 9;

fn python_usable(python: &Path) -> Option<String> {
    let out = Command::new(python)
        .args([
            "-c",
            "import sys;print('%d.%d' % sys.version_info[:2]);import venv, ensurepip",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let minor = text
        .split('.')
        .nth(1)
        .and_then(|m| m.parse::<u32>().ok())
        .unwrap_or(0);
    (minor >= MIN_MINOR).then_some(text)
}

fn read_lines<R: Read>(reader: R) -> Vec<String> {
    BufReader::new(reader)
        .lines()
        .map_while(Result::ok)
        .map(|l| l.trim_end().to_string())
        .filter(|l| !l.trim().is_empty())
        .collect()
}

/// Executa um comando repassando cada linha de saída para o log (stdout e stderr).
fn run_logged<F>(cmd: &mut Command, phase: Phase, log: &mut F) -> Result<(), String>
where
    F: FnMut(Phase, &str),
{
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("falha ao executar {:?}: {e}", cmd.get_program()))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let out_handle = stdout.map(|s| std::thread::spawn(move || read_lines(s)));
    let err_lines = stderr.map(read_lines).unwrap_or_default();
    let out_lines = out_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    let status = child.wait().map_err(|e| e.to_string())?;
    for line in out_lines.iter().chain(err_lines.iter()) {
        log(phase, line);
    }
    if !status.success() {
        return Err(format!("comando falhou ({status})"));
    }
    Ok(())
}

fn pip_install_args() -> Vec<String> {
    vec![
        "-m".into(),
        "pip".into(),
        "install".into(),
        "--disable-pip-version-check".into(),
        "--no-input".into(),
        "--progress-bar".into(),
        "off".into(),
    ]
}

/// Cria (ou recria) o venv. Se o venv existente está quebrado, apaga antes.
fn ensure_venv<F>(python: &Path, venv_dir: &Path, log: &mut F) -> Result<(), String>
where
    F: FnMut(Phase, &str),
{
    if let Some(existing) = venv_python(venv_dir) {
        if python_usable(&existing).is_some() {
            log(Phase::CreatingVenv, "venv existente reaproveitado");
            return Ok(());
        }
        log(
            Phase::CreatingVenv,
            "venv quebrado encontrado; recriando do zero",
        );
        let _ = fs::remove_dir_all(venv_dir);
    }
    if let Some(parent) = venv_dir.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    log(
        Phase::CreatingVenv,
        &format!("criando venv em {}", venv_dir.display()),
    );
    let mut cmd = Command::new(python);
    cmd.arg("-m").arg("venv").arg(venv_dir).arg("--clear");
    run_logged(&mut cmd, Phase::CreatingVenv, log)
        .map_err(|e| format!("não consegui criar o venv: {e}"))
}

fn install_gdown<F>(venv_dir: &Path, wheels: Option<&Path>, log: &mut F) -> Result<(), String>
where
    F: FnMut(Phase, &str),
{
    let python = venv_python(venv_dir).ok_or("venv sem interpretador")?;

    if let Some(dir) = wheels {
        log(
            Phase::Installing,
            &format!("instalando gdown offline de {}", dir.display()),
        );
        let mut cmd = Command::new(&python);
        cmd.args(pip_install_args())
            .arg("--no-index")
            .arg("--find-links")
            .arg(dir)
            .arg(GDOWN_SPEC);
        match run_logged(&mut cmd, Phase::Installing, log) {
            Ok(()) => return Ok(()),
            Err(err) => log(
                Phase::Installing,
                &format!("wheels do bundle não serviram ({err}); tentando o PyPI"),
            ),
        }
    }

    log(Phase::Installing, "instalando gdown do PyPI");
    let mut cmd = Command::new(&python);
    cmd.args(pip_install_args())
        .args(["--retries", "2", "--timeout", "30", "--upgrade", GDOWN_SPEC]);
    run_logged(&mut cmd, Phase::Installing, log)
}

fn gdown_version(gdown: &Path) -> Option<String> {
    let out = Command::new(gdown).arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().next().map(|l| l.trim().to_string())
}

/// Manifesto do Native Messaging Host (mesmo formato escrito pelo `install.sh`).
pub fn host_manifest(host_binary: &Path, extension_id: &str) -> String {
    format!(
        "{{\n  \"name\": \"{HOST_NAME}\",\n  \"description\": \"gdown-click: recebe link + cookies do Drive e entrega ao app\",\n  \"path\": \"{}\",\n  \"type\": \"stdio\",\n  \"allowed_origins\": [\"chrome-extension://{extension_id}/\"]\n}}\n",
        host_binary.display()
    )
}

fn host_dirs() -> Vec<(&'static str, PathBuf)> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    #[cfg(target_os = "macos")]
    {
        let support = home.join("Library/Application Support");
        vec![
            (
                "Brave",
                support.join("BraveSoftware/Brave-Browser/NativeMessagingHosts"),
            ),
            ("Google Chrome", support.join("Google/Chrome/NativeMessagingHosts")),
            ("Chromium", support.join("Chromium/NativeMessagingHosts")),
        ]
    }
    #[cfg(target_os = "linux")]
    {
        let config = dirs::config_dir().unwrap_or_else(|| home.join(".config"));
        vec![
            (
                "Brave",
                config.join("BraveSoftware/Brave-Browser/NativeMessagingHosts"),
            ),
            ("Google Chrome", config.join("google-chrome/NativeMessagingHosts")),
            ("Chromium", config.join("chromium/NativeMessagingHosts")),
            (
                "Chromium (Snap)",
                home.join("snap/chromium/common/chromium/NativeMessagingHosts"),
            ),
        ]
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = home;
        Vec::new()
    }
}

/// Registra o host em cada navegador instalado. Falhas viram aviso, não erro.
pub fn register_hosts<F>(
    host_binary: &Path,
    extension_id: &str,
    log: &mut F,
) -> (Vec<String>, Vec<String>)
where
    F: FnMut(Phase, &str),
{
    let mut written = Vec::new();
    let mut warnings = Vec::new();
    let desired = host_manifest(host_binary, extension_id);

    for (label, dir) in host_dirs() {
        let Some(browser_root) = dir.parent() else {
            continue;
        };
        if !browser_root.is_dir() {
            continue;
        }

        let manifest = dir.join(format!("{HOST_NAME}.json"));
        if fs::read_to_string(&manifest).ok().as_deref() == Some(desired.as_str()) {
            written.push(manifest.to_string_lossy().into_owned());
            continue;
        }
        if let Err(err) = fs::create_dir_all(&dir) {
            warnings.push(format!("{label}: não consegui criar {dir:?}: {err}"));
            continue;
        }
        match fs::write(&manifest, &desired) {
            Ok(()) => {
                log(Phase::Registering, &format!("host registrado em {label}"));
                written.push(manifest.to_string_lossy().into_owned());
            }
            Err(err) => {
                #[cfg(target_os = "macos")]
                warnings.push(format!(
                    "{label}: não consegui escrever {manifest:?} ({err}); conceda Acesso Total ao Disco em Ajustes → Permissões"
                ));
                #[cfg(not(target_os = "macos"))]
                warnings.push(format!(
                    "{label}: não consegui escrever {manifest:?} ({err})"
                ));
            }
        }
    }
    (written, warnings)
}

/// Faz tudo. Idempotente: se o gdown já funciona, só verifica e registra o host.
pub fn run<F>(
    venv_dir: &Path,
    resources: &Path,
    host_binary: Option<&Path>,
    extension_id: &str,
    log: &mut F,
) -> Result<SetupReport, String>
where
    F: FnMut(Phase, &str),
{
    let mut warnings = Vec::new();
    log(Phase::Checking, "verificando o ambiente do gdown");

    let mut installed_now = false;
    let mut version = venv_gdown(venv_dir).and_then(|existing| {
        log(
            Phase::Checking,
            &format!("gdown já instalado em {}", existing.display()),
        );
        gdown_version(&existing)
    });

    if version.is_none() {
        let bundled = bundled_python(resources).filter(|p| python_usable(p).is_some());
        if bundled.is_none() {
            warnings.push(
                "runtime Python do bundle não encontrado; usando o Python do sistema".to_string(),
            );
        }
        let python = bundled
            .or_else(|| pick_existing(&system_pythons()).filter(|p| python_usable(p).is_some()))
            .ok_or_else(|| {
                "não encontrei um Python 3.9+ para criar o venv do gdown".to_string()
            })?;
        log(
            Phase::CreatingVenv,
            &format!("usando Python em {}", python.display()),
        );

        ensure_venv(&python, venv_dir, log)?;
        install_gdown(venv_dir, bundled_wheels(resources).as_deref(), log)?;

        let gdown = venv_gdown(venv_dir).ok_or("gdown não apareceu no venv depois da instalação")?;
        log(Phase::Verifying, "conferindo a instalação");
        version = Some(
            gdown_version(&gdown).ok_or("`gdown --version` falhou depois da instalação")?,
        );
        installed_now = true;
    }

    let gdown = venv_gdown(venv_dir).ok_or("gdown ausente")?;
    crate::pyshim::install_into_venv(venv_dir);

    let mut hosts = Vec::new();
    if let Some(host) = host_binary {
        if host.is_file() {
            let (written, mut warns) = register_hosts(host, extension_id, log);
            warnings.append(&mut warns);
            hosts = written;
        } else {
            warnings.push(format!("binário do host não encontrado em {host:?}"));
        }
    }

    log(Phase::Done, "ambiente pronto");
    Ok(SetupReport {
        gdown: gdown.to_string_lossy().into_owned(),
        version,
        hosts,
        warnings,
        installed_now,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn venv_gdown_only_when_binary_exists() {
        let tmp = TempDir::new().unwrap();
        assert!(venv_gdown(tmp.path()).is_none());
        fs::create_dir_all(tmp.path().join("bin")).unwrap();
        fs::write(tmp.path().join("bin/gdown"), b"#!/bin/sh\n").unwrap();
        assert!(venv_gdown(tmp.path()).is_some());
    }

    #[test]
    fn pick_existing_returns_first_existing_file() {
        let tmp = TempDir::new().unwrap();
        let missing = tmp.path().join("nope");
        let real = tmp.path().join("python3");
        fs::write(&real, b"").unwrap();
        assert_eq!(pick_existing(&[missing, real.clone()]), Some(real));
        assert!(pick_existing(&[]).is_none());
    }

    #[test]
    fn host_manifest_is_valid_json_with_path_and_origin() {
        let raw = host_manifest(Path::new("/tmp/x/gdown-click-host"), DEFAULT_EXTENSION_ID);
        let value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(value["name"], HOST_NAME);
        assert_eq!(value["type"], "stdio");
        assert_eq!(value["path"], "/tmp/x/gdown-click-host");
        assert_eq!(
            value["allowed_origins"][0],
            format!("chrome-extension://{DEFAULT_EXTENSION_ID}/")
        );
    }

    #[test]
    fn wheels_present_requires_a_whl_file() {
        let tmp = TempDir::new().unwrap();
        assert!(!wheels_present(tmp.path()));
        fs::write(tmp.path().join("README.txt"), b"x").unwrap();
        assert!(!wheels_present(tmp.path()));
        fs::write(tmp.path().join("gdown-6.5.2-py3-none-any.whl"), b"x").unwrap();
        assert!(wheels_present(tmp.path()));
    }

    #[test]
    fn phases_have_stable_wire_names() {
        assert_eq!(Phase::Installing.as_str(), "installing");
        assert_eq!(Phase::Done.as_str(), "done");
    }
}
