//! The app's own glyphs, drawn as 16-point SVG paths like rune-kit's.

use rune::Icon;

pub static BACK: Icon = Icon {
    name: "ssfm-back",
    view: 16.0,
    body: r#"<path d="M10 3.5L5.5 8L10 12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub static FORWARD: Icon = Icon {
    name: "ssfm-forward",
    view: 16.0,
    body: r#"<path d="M6 3.5L10.5 8L6 12.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub static UP: Icon = Icon {
    name: "ssfm-up",
    view: 16.0,
    body: r#"<path d="M8 12.5V4M4.5 7.5L8 4L11.5 7.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub static REFRESH: Icon = Icon {
    name: "ssfm-refresh",
    view: 16.0,
    body: r#"<path d="M13 8a5 5 0 1 1-1.46-3.54" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/><path d="M13 2.75V6.5H9.25" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub static GRID: Icon = Icon {
    name: "ssfm-grid",
    view: 16.0,
    body: r#"<rect x="2.5" y="2.5" width="4.5" height="4.5" rx="1" stroke="currentColor"/><rect x="9" y="2.5" width="4.5" height="4.5" rx="1" stroke="currentColor"/><rect x="2.5" y="9" width="4.5" height="4.5" rx="1" stroke="currentColor"/><rect x="9" y="9" width="4.5" height="4.5" rx="1" stroke="currentColor"/>"#,
};

pub static LIST: Icon = Icon {
    name: "ssfm-list",
    view: 16.0,
    body: r#"<path d="M3 4.25H13M3 8H13M3 11.75H13" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#,
};

pub static SIDEBAR: Icon = Icon {
    name: "ssfm-sidebar",
    view: 16.0,
    body: r#"<rect x="2" y="2.75" width="12" height="10.5" rx="1.75" stroke="currentColor"/><path d="M6.5 3v10" stroke="currentColor"/>"#,
};

pub static HOME: Icon = Icon {
    name: "ssfm-home",
    view: 16.0,
    body: r#"<path d="M3 7.5L8 3l5 4.5V13H9.75V9.5h-3.5V13H3V7.5Z" stroke="currentColor" stroke-linejoin="round"/>"#,
};

pub static DRIVE: Icon = Icon {
    name: "ssfm-drive",
    view: 16.0,
    body: r#"<rect x="2" y="4" width="12" height="8" rx="1.5" stroke="currentColor"/><path d="M2 9h12" stroke="currentColor"/><circle cx="4.75" cy="10.5" r="0.75" fill="currentColor"/>"#,
};

pub static VIDEO: Icon = Icon {
    name: "ssfm-video",
    view: 16.0,
    body: r#"<rect x="2" y="3.5" width="12" height="9" rx="1.5" stroke="currentColor"/><path d="M6.75 6.25L10.25 8L6.75 9.75V6.25Z" fill="currentColor"/>"#,
};

pub static AUDIO: Icon = Icon {
    name: "ssfm-audio",
    view: 16.0,
    body: r#"<path d="M6.5 11V4.5L12 3.25V9.5" stroke="currentColor" stroke-linejoin="round"/><circle cx="5" cy="11" r="1.5" stroke="currentColor"/><circle cx="10.5" cy="9.5" r="1.5" stroke="currentColor"/>"#,
};
