//! xmem online in the layer: The Beginning of 6M built in.
//!
//! The game side is `victory-online-game`, shared with the app that attaches
//! to a running game; here it is seated before the title runs, when the run
//! asks for it (`VICTORY_ONLINE=1`). Without that nothing of the title is
//! touched.

/// Whether xmem online is asked for (`VICTORY_ONLINE=1`).
pub fn asked() -> bool {
    std::env::var("VICTORY_ONLINE").is_ok_and(|v| v.trim() == "1")
}

/// Whether it runs among the title's scripts.
pub fn running() -> bool {
    victory_online_game::running()
}

/// Seats the game side among the title's scripts, if xmem online is asked
/// for and the title is the build it knows; starts the session the settings
/// ask for.
///
/// # Safety
/// The image of `size` bytes at `base` stays mapped and nothing of it runs yet.
pub unsafe fn install(base: usize, size: usize) {
    if !asked() {
        return;
    }
    if let Some(state) = victory_core::menu::state_dir() {
        victory_online_game::set_tune_file(state.join("online-tune.txt"));
    }
    // SAFETY: as this function's.
    match unsafe { victory_online_game::install(base, size) } {
        Ok(found) => tracing::info!(
            found = found.commands,
            of = found.of,
            people = found.people,
            vehicles = found.vehicles,
            "online: installed, the layer rides on the title's scripts"
        ),
        Err(why) => {
            tracing::warn!(%why, "online: off");
            return;
        }
    }
    // The sign in the game's corner while a session is asked for (the
    // menu's Indicator row turns it off).
    victory_online_game::show_indicator(false);
    // The session the settings ask for starts with the game; the menu can
    // start another.
    let settings = victory_online::Settings::from_env();
    if settings.mode != victory_online::Mode::Off
        && let Err(why) = victory_online::start(&settings)
    {
        victory_core::menu::needs_attention("VICTORY_ONLINE_SESSION", &why);
    }
    if let Some(port) = std::env::var("VICTORY_ONLINE_DEBUG")
        .ok()
        .and_then(|v| v.trim().parse::<u16>().ok())
        .filter(|p| *p != 0)
    {
        victory_online_game::open_test_port(port);
    }
}
