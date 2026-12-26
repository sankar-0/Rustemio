//! 24×24 stroke icons.
pub const HOME: &str = r#"<path d="M3 10.5 12 3l9 7.5V20a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 20z"/><path d="M9.5 21.5V14h5v7.5"/>"#;
pub const COMPASS: &str = r#"<circle cx="12" cy="12" r="9.5"/><path d="m16 8-2.2 5.8L8 16l2.2-5.8z"/>"#;
pub const LIBRARY: &str = r#"<rect x="3" y="9" width="18" height="12" rx="2"/><path d="M5.5 5.8h13M8 2.8h8"/>"#;
pub const CALENDAR: &str = r#"<rect x="3" y="4.5" width="18" height="17" rx="2"/><path d="M8 2.5v4M16 2.5v4M3 10h18M8 14h.01M12 14h.01M16 14h.01M8 18h.01M12 18h.01"/>"#;
pub const PUZZLE: &str = r#"<path d="M9 4.5a2.5 2.5 0 0 1 5 0V6h4a1.5 1.5 0 0 1 1.5 1.5V11H18a2.5 2.5 0 0 0 0 5h1.500V19.500A1.500 1.500 0 0 1 18 21h-4v-1.500a2.500 2.500 0 0 0-5 0V21H5.500A1.500 1.500 0 0 1 4 19.500V7.500A1.500 1.500 0 0 1 5.500 6H9z"/>"#;
pub const GEAR: &str = r#"<path d="M4 6h9M17 6h3M4 12h3M11 12h9M4 18h9M17 18h3"/><circle cx="15" cy="6" r="2"/><circle cx="9" cy="12" r="2"/><circle cx="15" cy="18" r="2"/>"#;
pub const SEARCH: &str = r#"<circle cx="11" cy="11" r="7.500"/><path d="m21 21-4.600-4.600"/>"#;
/// The app's own mark: a moon behind a play button.
pub const MARK: &str = r#"<path d="M9.2 5.7a6.4 6.4 0 0 0 0 12.600z" opacity=".5"/><path d="M13.300 6.500v11l8.200-5.500z"/>"#;
pub const PLAY: &str = r#"<path d="M7 4.500v15l12.500-7.500z"/>"#;
pub const PAUSE: &str = r#"<rect x="6" y="4.500" width="4" height="15" rx="1"/><rect x="14" y="4.500" width="4" height="15" rx="1"/>"#;
pub const PLUS: &str = r#"<path d="M12 5v14M5 12h14"/>"#;
pub const CHECK: &str = r#"<path d="m4.500 12.500 5 5 10-11"/>"#;
pub const EYE: &str = r#"<path d="M2 12s3.500-7 10-7 10 7 10 7-3.500 7-10 7-10-7-10-7z"/><circle cx="12" cy="12" r="3"/>"#;
pub const CLOSE: &str = r#"<path d="M6 6l12 12M18 6 6 18"/>"#;
/// In an RTL interface "back" points right.
pub const BACK: &str = r#"<path d="m9 5 7 7-7 7"/>"#;
pub const FORWARD: &str = r#"<path d="m15 5-7 7 7 7"/>"#;
pub const DOWN: &str = r#"<path d="m6 9 6 6 6-6"/>"#;
pub const FULL: &str = r#"<path d="M4 9V5.500A1.500 1.500 0 0 1 5.500 4H9M15 4h3.500A1.500 1.500 0 0 1 20 5.500V9M20 15v3.500a1.500 1.500 0 0 1-1.500 1.500H15M9 20H5.500A1.500 1.500 0 0 1 4 18.500V15"/>"#;
pub const VOLUME: &str = r#"<path d="M4 9.500v5h3.500L12.500 19V5L7.500 9.500z"/><path d="M16 9a4 4 0 0 1 0 6M18.800 6.300a8 8 0 0 1 0 11.400"/>"#;
pub const MUTE: &str = r#"<path d="M4 9.500v5h3.500L12.500 19V5L7.500 9.500z"/><path d="m17 9.500 5 5M22 9.500l-5 5"/>"#;
pub const SUBS: &str = r#"<rect x="2.500" y="5" width="19" height="14" rx="2.500"/><path d="M6.500 14.500h5M14.500 14.500h3M6.500 11h2.500M12 11h5.500"/>"#;
pub const AUDIO: &str = r#"<path d="M4 10v4M8 7v10M12 4v16M16 8v8M20 10.500v3"/>"#;
pub const SPEED: &str = r#"<path d="M4.500 18.500a9.500 9.500 0 1 1 15 0"/><path d="m12 14 4-5"/>"#;
pub const NEXT: &str = r#"<path d="M5 5v14l10-7zM19 5v14"/>"#;
pub const FIT: &str = r#"<rect x="2.500" y="5" width="19" height="14" rx="2"/><path d="M7 9.500v5M17 9.500v5"/>"#;
pub const BACK10: &str = r#"<path d="M4 4v5h5"/><path d="M4.600 9A8.500 8.500 0 1 1 3.500 13"/>"#;
pub const FWD10: &str = r#"<path d="M20 4v5h-5"/><path d="M19.400 9A8.500 8.500 0 1 0 20.500 13"/>"#;
pub const USER: &str = r#"<circle cx="12" cy="8" r="4.500"/><path d="M4 21a8 8 0 0 1 16 0"/>"#;
pub const TRASH: &str = r#"<path d="M4 6.500h16M9 6.500V4h6v2.500M6 6.500 7 21h10l1-14.500M10 11v6M14 11v6"/>"#;
pub const FILM: &str = r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M7.500 4v16M16.500 4v16M3 12h18M3 8h4.500M3 16h4.500M16.500 8H21M16.500 16H21"/>"#;
pub const HEART: &str = r#"<path d="M12 20.500S3 15.500 3 9.200A4.700 4.700 0 0 1 12 7a4.700 4.700 0 0 1 9 2.200c0 6.300-9 11.300-9 11.300z"/>"#;
pub const LINK: &str = r#"<path d="M10 14a4.500 4.500 0 0 0 6.400 0l3-3A4.500 4.500 0 0 0 13 4.600l-1 1M14 10a4.500 4.500 0 0 0-6.400 0l-3 3a4.500 4.500 0 0 0 6.400 6.400l1-1"/>"#;
pub const GRIP: &str = r#"<path d="M5 8.500h14M5 15.500h14"/>"#;
pub const LIST: &str = r#"<path d="M8 6h13M8 12h13M8 18h13M3.500 6h.01M3.500 12h.01M3.500 18h.01"/>"#;
