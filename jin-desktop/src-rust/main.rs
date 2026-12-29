use clap::{Parser, ValueEnum};
use jin_desktop::{start_server, ServerConfig};
use jin_desktop_host::DesktopHost;
use std::path::PathBuf;
use std::process::{Command, Stdio};

#[derive(Copy, Clone, Debug, Eq, PartialEq, ValueEnum)]
enum BrowserMode {
    Auto,
    Default,
    None,
}

#[derive(Debug, Parser)]
#[command(
    name = "jin-desktop",
    version,
    about = "Jin Desktop — Pure-Rust autonomous coding workbench with expandable Live Preview"
)]
struct Cli {
    /// Workspace directory to inspect and edit
    #[arg(short, long, value_name = "PATH")]
    workdir: Option<PathBuf>,

    /// Loopback TCP port to bind on 127.0.0.1 (0 picks an available port)
    #[arg(short, long, default_value_t = 0)]
    port: u16,

    /// Run in headless server mode without opening a desktop window
    #[arg(long)]
    headless: bool,

    /// Print the authenticated URL without launching a window
    #[arg(long)]
    no_open: bool,

    /// Window launch strategy: auto (app window if Chromium/Edge/Brave is available), default browser, or none
    #[arg(long, value_enum, default_value_t = BrowserMode::Auto)]
    browser: BrowserMode,
}

fn spawn_detached(cmd: &mut Command) -> bool {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

fn launch_app_window(url: &str, mode: BrowserMode) -> &'static str {
    if mode == BrowserMode::None {
        return "none";
    }

    if mode == BrowserMode::Auto {
        let app_arg = format!("--app={url}");

        #[cfg(target_os = "linux")]
        {
            for bin in [
                "google-chrome",
                "chromium",
                "chromium-browser",
                "brave-browser",
                "microsoft-edge",
            ] {
                if spawn_detached(Command::new(bin).arg(&app_arg).arg("--new-window")) {
                    return "app-window";
                }
            }
        }

        #[cfg(target_os = "macos")]
        {
            for app_bin in [
                "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
                "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
                "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
                "/Applications/Chromium.app/Contents/MacOS/Chromium",
            ] {
                if std::path::Path::new(app_bin).exists()
                    && spawn_detached(Command::new(app_bin).arg(&app_arg).arg("--new-window"))
                {
                    return "app-window";
                }
            }
        }

        #[cfg(target_os = "windows")]
        {
            for bin in [
                "msedge.exe",
                "chrome.exe",
                r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
                r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
                r"C:\Program Files\Google\Chrome\Application\chrome.exe",
                r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
            ] {
                if spawn_detached(Command::new(bin).arg(&app_arg).arg("--new-window")) {
                    return "app-window";
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        if spawn_detached(Command::new("xdg-open").arg(url)) {
            return "default-browser";
        }
    }

    #[cfg(target_os = "macos")]
    {
        if spawn_detached(Command::new("open").arg(url)) {
            return "default-browser";
        }
    }

    #[cfg(target_os = "windows")]
    {
        if spawn_detached(Command::new("cmd").args(["/C", "start", "", url])) {
            return "default-browser";
        }
    }

    "manual"
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let workdir = cli
        .workdir
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    let host = match DesktopHost::new(workdir.clone()) {
        Ok(h) => h,
        Err(err) => {
            eprintln!("Failed to initialize Jin Desktop runtime: {err}");
            std::process::exit(1);
        }
    };

    let server = match start_server(
        host,
        ServerConfig {
            port: cli.port,
            workdir: workdir.clone(),
            auth_token: None,
        },
    )
    .await
    {
        Ok(s) => s,
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    };

    let url = server.launch_url();
    println!("Jin Desktop (Pure Rust) listening at {}", server.base_url());
    println!("Workspace: {}", workdir.display());

    if !cli.headless && !cli.no_open {
        let mode_label = launch_app_window(&url, cli.browser);
        if mode_label == "manual" || mode_label == "none" {
            println!("Open this authenticated URL in your browser:\n  {url}");
        }
    } else {
        println!("Open this authenticated URL:\n  {url}");
    }

    println!("Press Ctrl+C to stop Jin Desktop.");
    let _ = tokio::signal::ctrl_c().await;
    server.shutdown().await;
}
