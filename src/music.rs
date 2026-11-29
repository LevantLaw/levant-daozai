//! 音乐：系统媒体会话、各播放器适配、歌词、播放页与设置。

#[cfg(windows)]
pub(crate) mod compat;
pub(crate) mod cover;
#[cfg(windows)]
pub(crate) mod diagnostics;
pub mod lyrics;
pub(crate) mod lyrics_state;
pub(crate) mod page;
pub(crate) mod playback;
pub(crate) mod players;
pub(crate) mod settings;

pub use playback::{
    shared, spawn_poller, ControlWorker, MediaKind, NowPlaying, Poller, Shared, Transport,
    POLL_BACKGROUND, POLL_FAST, POLL_LYRICS,
};
pub use playback::seek;
pub(crate) use lyrics_state::LyricsState;
#[cfg(test)]
pub(crate) use lyrics_state::LyricSong;
#[cfg(test)]
pub(crate) use playback::is_qqmusic;
