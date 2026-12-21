// Keep the desktop process, proxy, credential store, and multi-window workspace
// out of Android builds. Android gets a deliberately limited shell until native
// credential storage, account isolation, and VpnService are implemented.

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
