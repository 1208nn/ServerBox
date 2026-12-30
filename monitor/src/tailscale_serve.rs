//! `[server] tailscale_serve`: serve this Monitor over HTTPS on the machine's
//! Tailscale name (`https://<host>.<tailnet>.ts.net`) through `tailscale serve`.
//!
//! Tailscale terminates TLS with its Let's Encrypt certificate and proxies to
//! loopback, which the Monitor already treats as a secure transport — so the
//! App connects over ordinary HTTPS with no plaintext opt-in. Applied once at
//! startup: turning the setting off removes only the handler that proxies to
//! this Monitor.

use std::sync::Arc;

use serde_json::Value;
use sbm_parser::script::shell_quote_unix as q;

use crate::api::server::AppState;

const HTTPS_PORT: u16 = 443;
const MARK: &str = "### sbm ";

fn target(port: u16, tls: bool) -> String {
    format!("{}://127.0.0.1:{port}", if tls { "https+insecure" } else { "http" })
}

fn enable_command(port: u16, tls: bool) -> String {
    format!("tailscale serve --bg --https={HTTPS_PORT} --yes {}", q(&target(port, tls)))
}

fn disable_command() -> String {
    format!("tailscale serve --https={HTTPS_PORT} --yes off")
}

fn status_command() -> String {
    format!(
        "echo '{MARK}status'; command -v tailscale >/dev/null 2>&1 && tailscale status --json 2>/dev/null; \
         echo; echo '{MARK}serve'; command -v tailscale >/dev/null 2>&1 && tailscale serve status --json 2>/dev/null; \
         echo; true"
    )
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Status {
    dns_name: Option<String>,
    enabled: bool,
}

fn section<'a>(out: &'a str, name: &str) -> &'a str {
    let marker = format!("{MARK}{name}\n");
    let Some((_, rest)) = out.split_once(&marker) else {
        return "";
    };
    rest.split_once("\n### sbm ").map_or(rest, |(part, _)| part).trim()
}

fn parse_status(out: &str, port: u16, tls: bool) -> Status {
    let dns_name = serde_json::from_str::<Value>(section(out, "status"))
        .ok()
        .and_then(|v| v["Self"]["DNSName"].as_str().map(|s| s.trim_end_matches('.').to_string()))
        .filter(|s| !s.is_empty());
    let enabled = serde_json::from_str::<Value>(section(out, "serve"))
        .ok()
        .and_then(|v| v["Web"].as_object().cloned())
        .is_some_and(|web| {
            let want = normalize(&target(port, tls));
            web.iter().any(|(host_port, config)| {
                host_port.rsplit_once(':').is_some_and(|(_, p)| p == HTTPS_PORT.to_string())
                    && config["Handlers"]["/"]["Proxy"].as_str().is_some_and(|proxy| normalize(proxy) == want)
            })
        });
    Status { dns_name, enabled }
}

fn normalize(proxy: &str) -> String {
    let proxy = proxy.trim().trim_end_matches('/');
    proxy.strip_prefix("http://").unwrap_or(proxy).to_ascii_lowercase()
}

fn serving(name: &str, port: u16, tls: bool) {
    let local = target(port, tls);
    match name {
        "" => tracing::info!("Tailscale Serve: {local} -> port {HTTPS_PORT}"),
        _ => tracing::info!("Tailscale Serve: https://{name} -> {local}"),
    }
}

fn detail(out: &crate::api::exec::ExecResponse) -> String {
    let text = if out.stderr.trim().is_empty() { &out.stdout } else { &out.stderr };
    text.trim().chars().take(300).collect()
}

#[cfg(unix)]
pub async fn apply(state: Arc<AppState>) {
    let server = state.config.get_server();
    let Some(want) = server.tailscale_serve else { return };
    let limits = &state.remote_access.exec;
    if want && !matches!(server.host.as_str(), "0.0.0.0" | "::" | "[::]" | "127.0.0.1" | "::1" | "localhost") {
        tracing::warn!(
            "[server] tailscale_serve needs the Monitor on loopback or a wildcard address; it listens on {}",
            server.host
        );
    }

    let status = crate::api::exec::run(&status_command(), None, None, limits).await;
    let parsed = status
        .as_ref()
        .ok()
        .filter(|out| out.exit_code == Some(0))
        .map(|out| parse_status(&out.stdout, server.port, server.tls.is_some()))
        .unwrap_or_default();
    let name = parsed.dns_name.as_deref().unwrap_or("");

    if want == parsed.enabled {
        if want {
            serving(name, server.port, server.tls.is_some());
        }
        return;
    }

    let command = if want {
        enable_command(server.port, server.tls.is_some())
    } else {
        disable_command()
    };
    match crate::api::exec::run(&command, None, None, limits).await {
        Ok(out) if out.exit_code == Some(0) => {
            if want {
                serving(name, server.port, server.tls.is_some());
            } else {
                tracing::info!("Tailscale Serve: stopped serving this Monitor");
            }
        }
        Ok(out) => {
            tracing::warn!(
                "Tailscale Serve could not {} this Monitor: {}",
                if want { "enable" } else { "disable" },
                detail(&out),
            );
        }
        Err(e) => {
            tracing::warn!(
                "Tailscale Serve could not {} this Monitor: {e}",
                if want { "enable" } else { "disable" },
            );
        }
    }
}

#[cfg(not(unix))]
pub async fn apply(state: Arc<AppState>) {
    if state.config.get_server().tailscale_serve == Some(true) {
        tracing::warn!("[server] tailscale_serve is not supported on this platform");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn serve(proxy: &str) -> String {
        format!(
            "### sbm status\n{{\"Self\":{{\"DNSName\":\"box.tail.ts.net.\"}}}}\n\n\
             ### sbm serve\n{{\"TCP\":{{\"443\":{{\"HTTPS\":true}}}},\"Web\":{{\"box.tail.ts.net:443\":\
             {{\"Handlers\":{{\"/\":{{\"Proxy\":\"{proxy}\"}}}}}}}}}}\n"
        )
    }

    #[test]
    fn commands_quote_the_target_and_turn_off_only_port_443() {
        assert_eq!(target(3770, false), "http://127.0.0.1:3770");
        assert_eq!(target(3770, true), "https+insecure://127.0.0.1:3770");
        assert_eq!(enable_command(3770, false), "tailscale serve --bg --https=443 --yes 'http://127.0.0.1:3770'");
        assert_eq!(disable_command(), "tailscale serve --https=443 --yes off");
    }

    #[test]
    fn status_reads_the_dns_name_and_whether_this_monitor_is_served() {
        let s = parse_status(&serve("http://127.0.0.1:3770"), 3770, false);
        assert_eq!(s.dns_name.as_deref(), Some("box.tail.ts.net"));
        assert!(s.enabled);
        assert!(parse_status(&serve("http://127.0.0.1:3770/"), 3770, false).enabled);
        assert!(!parse_status(&serve("http://127.0.0.1:3771"), 3770, false).enabled);
        assert!(!parse_status(&serve("http://127.0.0.1:3770"), 3770, true).enabled);
        assert!(!parse_status("", 3770, false).enabled);
        assert_eq!(parse_status("", 3770, false).dns_name, None);
    }
}
