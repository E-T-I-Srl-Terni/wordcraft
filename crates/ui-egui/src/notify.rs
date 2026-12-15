//! Desktop notifications: telling the person when something finishes while the window isn't in
//! front — the AI Assistant's turn ending, for now.
//!
//! Linux goes through the session bus's freedesktop notification service
//! (`org.freedesktop.Notifications`), over the same `zbus` [`crate::desktop_theme`] uses for the
//! system theme. Elsewhere (macOS, Windows, the web) there is no desktop notification here yet,
//! and the call does nothing; the app's own live-region announcement (`crate::announce`) still
//! happens everywhere.

/// Shows a desktop notification, best effort: no notification service, a refused call or anything
/// else just means no notification — nothing is waited for and nothing is said. D-Bus calls
/// block, so the call runs on its own short-lived thread.
#[cfg(target_os = "linux")]
pub fn desktop(summary: &str, body: &str) {
    let summary = summary.to_string();
    let body = body.to_string();
    let _ = std::thread::Builder::new().name("desktop-notify".into()).spawn(move || {
        let Ok(connection) = zbus::blocking::Connection::session() else {
            return;
        };
        // The freedesktop `Notify` call: the app's name, no notification to replace (0), the
        // app's own icon, the summary and body, no actions, no hints, the service's own expiry.
        // The empty actions marshal as `as` and the empty hints as `a{sv}`, the method's types.
        // The spec's path first; KDE's service answers at the capitalised one, and the two are
        // different D-Bus paths, so the other is tried when the first fails (no service, no such
        // object or method, or anything else: the next path is as cheap as the last try).
        for path in ["/org/freedesktop/notifications", "/org/freedesktop/Notifications"] {
            let answer = connection.call_method(
                Some("org.freedesktop.Notifications"),
                path,
                Some("org.freedesktop.Notifications"),
                "Notify",
                &(
                    "WordCraft",
                    0_u32,
                    "ai.storyteller.wordcraft",
                    summary.as_str(),
                    body.as_str(),
                    Vec::<String>::new(),
                    std::collections::HashMap::<String, zbus::zvariant::Value>::new(),
                    -1_i32,
                ),
            );
            if answer.is_ok() {
                return;
            }
        }
    });
}

/// Elsewhere there is no desktop notification here yet: nothing happens, and nothing is owed.
#[cfg(not(target_os = "linux"))]
pub fn desktop(_summary: &str, _body: &str) {}
