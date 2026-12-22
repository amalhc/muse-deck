// Keep the desktop process, proxy, credential store, and multi-window workspace
// out of Android builds. Android uses its native Keystore-backed profile vault and
// WireGuard VpnService plugin; isolated browser account sessions remain unimplemented.

#[cfg(not(target_os = "android"))]
mod wgconf;
#[cfg(not(target_os = "android"))]
mod vault;
#[cfg(not(target_os = "android"))]
mod forwarder;
#[cfg(not(target_os = "android"))]
mod tunnel;

#[cfg(not(target_os = "android"))]
mod desktop;
#[cfg(not(target_os = "android"))]
pub use desktop::run;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::run;
