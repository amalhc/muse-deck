//! WireGuard userspace tunnel process management using the pinned wireproxy sidecar.
use crate::wgconf::parse_wireguard_config;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    net::{IpAddr, TcpListener, TcpStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};
use uuid::Uuid;
use zeroize::Zeroizing;

pub struct Tunnel {
    child: Child,
    http_port: u16,
    config_path: PathBuf,
    http_username: Zeroizing<String>,
    http_password: Zeroizing<String>,
    #[cfg(windows)]
    job: JobHandle,
}

#[cfg(windows)]
struct JobHandle(windows_sys::Win32::Foundation::HANDLE);

// SAFETY: the handle is only closed on drop and assigned once during spawn; it is not used concurrently.
#[cfg(windows)]
unsafe impl Send for JobHandle {}

#[cfg(windows)]
impl Drop for JobHandle {
    fn drop(&mut self) {
        // SAFETY: this handle is created by CreateJobObjectW and closed exactly once here.
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
fn assign_kill_on_close(child: &Child) -> Result<JobHandle, String> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    // SAFETY: null security attributes/name are valid; the job handle is checked before use.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return Err(format!("Cannot create WireGuard process job: {}", std::io::Error::last_os_error()));
        }
        let handle = JobHandle(job);
        // SAFETY: the all-zero state is valid before setting the one limit flag.
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: info is fully initialized and remains alive for the duration of the call.
        if SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        ) == 0 {
            return Err(format!("Cannot enable kill-on-close for WireGuard process: {}", std::io::Error::last_os_error()));
        }
        // SAFETY: child.as_raw_handle() is valid while the Child is alive; job is a valid job handle.
        if AssignProcessToJobObject(job, child.as_raw_handle() as _) == 0 {
            return Err(format!("Cannot attach WireGuard sidecar to its process job: {}", std::io::Error::last_os_error()));
        }
        Ok(handle)
    }
}

impl Tunnel {
    pub fn start<R: tauri::Runtime>(app: &AppHandle<R>, config_text: &str) -> Result<Self, String> {
        let parsed = parse_wireguard_config(config_text)?;
        let summary = parsed.summary();
        if !summary.full_tunnel {
            return Err("This VPN profile must include both IPv4 and IPv6 default routes; refusing a partial tunnel.".into());
        }
        if summary.dns_servers.is_empty() {
            return Err("This VPN profile has no DNS server. Add a literal DNS IP to prevent fallback to system DNS.".into());
        }

        let (http_port, health_port) = reserve_loopback_ports()?;
        let runtime_dir = app.path().app_data_dir()
            .map_err(|e| format!("Cannot locate application data directory: {e}"))?
            .join("tunnel-runtime");
        fs::create_dir_all(&runtime_dir).map_err(|e| format!("Cannot create tunnel runtime directory: {e}"))?;
        set_private_dir(&runtime_dir)?;
        cleanup_stale_configs(&runtime_dir)?;

        let private_key = parsed.private_key_for_process();
        let preshared_key = parsed.preshared_key_for_process();
        let http_username = Zeroizing::new(random_token()?);
        let http_password = Zeroizing::new(random_token()?);
        let config_text = parsed.to_wireproxy_config(http_port);
        let config_path = runtime_dir.join(format!("wireproxy-{}.conf", Uuid::new_v4()));
        write_private_config(&config_path, config_text.as_str())?;

        let binary = match app.path().resolve_external_bin("wireproxy") {
            Ok(path) => path,
            Err(error) => {
                let _ = fs::remove_file(&config_path);
                return Err(format!("Bundled wireproxy binary is unavailable. Run npm run fetch:wireproxy before building: {error}"));
            }
        };
        let info_addr = format!("127.0.0.1:{health_port}");
        let mut command = Command::new(binary);
        command
            .arg("-c")
            .arg(&config_path)
            .arg("-i")
            .arg(&info_addr)
            .env("MUSE_DECK_WG_PRIVATE_KEY", private_key.as_str())
            .env("MUSE_DECK_PROXY_USER", http_username.as_str())
            .env("MUSE_DECK_PROXY_PASS", http_password.as_str())
            .env("GOMEMLIMIT", "32MiB")
            .env("GOGC", "50")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        #[cfg(target_os = "linux")]
        // SAFETY: pre_exec runs after fork; the closure uses only async-signal-safe libc calls.
        unsafe {
            use std::os::unix::process::CommandExt;
            let parent_pid = libc::getpid();
            command.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                if libc::getppid() != parent_pid {
                    libc::kill(libc::getpid(), libc::SIGTERM);
                }
                Ok(())
            });
        }
        if let Some(key) = &preshared_key {
            command.env("MUSE_DECK_WG_PRESHARED_KEY", key.as_str());
        }
        let spawn_result = command.spawn();
        // Remove secret copies held by the parent-side Command builder immediately.
        command
            .env_remove("MUSE_DECK_WG_PRIVATE_KEY")
            .env_remove("MUSE_DECK_WG_PRESHARED_KEY")
            .env_remove("MUSE_DECK_PROXY_USER")
            .env_remove("MUSE_DECK_PROXY_PASS");
        let mut child = match spawn_result {
            Ok(child) => child,
            Err(error) => {
                let _ = fs::remove_file(&config_path);
                return Err(format!("Could not start WireGuard tunnel sidecar: {error}"));
            }
        };

        #[cfg(windows)]
        let job = match assign_kill_on_close(&child) {
            Ok(job) => job,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_file(&config_path);
                return Err(format!("Secure WireGuard process lifecycle could not be established: {error}"));
            }
        };

        if let Err(error) = wait_for_http_listener(&mut child, http_port, Duration::from_secs(20)) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&config_path);
            return Err(error);
        }

        // The sidecar has parsed the config once its local HTTP proxy listener is live.
        // Remove the non-secret temporary config immediately after startup.
        let _ = fs::remove_file(&config_path);

        Ok(Self {
            child,
            http_port,
            config_path,
            http_username,
            http_password,
            #[cfg(windows)]
            job,
        })
    }

    pub fn proxy_url(&self) -> Zeroizing<String> {
        Zeroizing::new(format!(
            "http://{}:{}@127.0.0.1:{}",
            self.http_username.as_str(),
            self.http_password.as_str(),
            self.http_port
        ))
    }

    pub fn http_credentials(&self) -> (String, String) {
        (self.http_username.as_str().to_string(), self.http_password.as_str().to_string())
    }

    pub fn http_port(&self) -> u16 {
        self.http_port
    }

    pub fn is_running(&mut self) -> Result<bool, String> {
        match self.child.try_wait().map_err(|e| format!("Cannot inspect WireGuard process: {e}"))? {
            Some(_) => Ok(false),
            None => Ok(true),
        }
    }

    pub fn stop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        #[cfg(windows)]
        let _ = &self.job; // The job handle closes with Tunnel and kills any remaining child process.
        let _ = fs::remove_file(&self.config_path);
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        self.stop();
    }
}

fn cleanup_stale_configs(directory: &std::path::Path) -> Result<(), String> {
    let entries = fs::read_dir(directory)
        .map_err(|e| format!("Cannot inspect tunnel runtime directory: {e}"))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path.file_name().and_then(|value| value.to_str()).unwrap_or("");
        if name.starts_with("wireproxy-") && name.ends_with(".conf") {
            let _ = fs::remove_file(path);
        }
    }
    Ok(())
}

fn random_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("Secure random generator unavailable: {e}"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn reserve_loopback_ports() -> Result<(u16, u16), String> {
    let http_listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Cannot reserve the local HTTP proxy port: {e}"))?;
    let http_port = http_listener.local_addr().map_err(|e| e.to_string())?.port();
    let health_listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Cannot reserve the tunnel health port: {e}"))?;
    let health_port = health_listener.local_addr().map_err(|e| e.to_string())?.port();
    if http_port == health_port {
        return Err("Could not reserve distinct local tunnel ports.".into());
    }
    Ok((http_port, health_port))
}

fn wait_for_http_listener(child: &mut Child, port: u16, timeout: Duration) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait().map_err(|e| format!("Cannot inspect WireGuard process: {e}"))? {
            return Err(format!("WireGuard sidecar exited during startup (status {status})."));
        }
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err("WireGuard HTTP proxy endpoint did not start within 20 seconds.".into());
        }
        thread::sleep(Duration::from_millis(200));
    }
}

#[cfg(unix)]
fn set_private_dir(path: &std::path::Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
        .map_err(|e| format!("Cannot secure tunnel runtime directory: {e}"))
}

#[cfg(not(unix))]
fn set_private_dir(_path: &std::path::Path) -> Result<(), String> {
    Ok(())
}

#[cfg(unix)]
fn write_private_config(path: &std::path::Path, config: &str) -> Result<(), String> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| format!("Cannot create protected tunnel config: {e}"))?;
    file.write_all(config.as_bytes()).and_then(|_| file.sync_all())
        .map_err(|e| format!("Cannot write protected tunnel config: {e}"))?;
    Ok(())
}

#[cfg(not(unix))]
fn write_private_config(path: &std::path::Path, config: &str) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("Cannot create protected tunnel config: {e}"))?;
    file.write_all(config.as_bytes()).and_then(|_| file.sync_all())
        .map_err(|e| format!("Cannot write protected tunnel config: {e}"))?;
    Ok(())
}

pub fn probe_public_ip(proxy_url: Option<&str>) -> Result<String, String> {
    let mut builder = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(4))
        .timeout_read(Duration::from_secs(4))
        .timeout_write(Duration::from_secs(4));
    if let Some(proxy_url) = proxy_url {
        let proxy = ureq::Proxy::new(proxy_url)
            .map_err(|e| format!("Invalid local HTTP proxy proxy configuration: {e}"))?;
        builder = builder.proxy(proxy);
    }
    let agent = builder.build();
    for endpoint in ["https://api.ipify.org", "https://icanhazip.com"] {
        if let Ok(response) = agent.get(endpoint).call() {
            if let Ok(body) = response.into_string() {
                if let Ok(address) = body.trim().parse::<IpAddr>() {
                    return Ok(address.to_string());
                }
            }
        }
    }
    Err("Could not verify the public exit IP.".into())
}
