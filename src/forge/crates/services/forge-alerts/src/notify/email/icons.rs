//! The pictures of alert emails: icons compiled in as PNG, because mail
//! programs show no SVG. The transport attaches the ones a mail uses.

/// An icon, by its name and colour in `assets/email/icons/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    BellRingWhite,
    BoxBlue,
    BoxGrey,
    CheckWhite,
    ClockBlue,
    CpuWhite,
    DatabaseBlue,
    EyeOffWhite,
    FileBadgeWhite,
    FolderTreeBlue,
    HardDriveWhite,
    HeartCrackWhite,
    HexagonBlue,
    LayersBlue,
    MemoryStickWhite,
    PackageWhite,
    PowerOffWhite,
    RocketWhite,
    RotateCcwBlue,
    SendWhite,
    ServerBlue,
    ServerGreen,
    ServerGrey,
    ServerRed,
    SquareTerminalWhite,
    TagWhite,
    UnplugWhite,
    XWhite,
}

impl Icon {
    pub const ALL: [Icon; 28] = [
        Icon::BellRingWhite,
        Icon::BoxBlue,
        Icon::BoxGrey,
        Icon::CheckWhite,
        Icon::ClockBlue,
        Icon::CpuWhite,
        Icon::DatabaseBlue,
        Icon::EyeOffWhite,
        Icon::FileBadgeWhite,
        Icon::FolderTreeBlue,
        Icon::HardDriveWhite,
        Icon::HeartCrackWhite,
        Icon::HexagonBlue,
        Icon::LayersBlue,
        Icon::MemoryStickWhite,
        Icon::PackageWhite,
        Icon::PowerOffWhite,
        Icon::RocketWhite,
        Icon::RotateCcwBlue,
        Icon::SendWhite,
        Icon::ServerBlue,
        Icon::ServerGreen,
        Icon::ServerGrey,
        Icon::ServerRed,
        Icon::SquareTerminalWhite,
        Icon::TagWhite,
        Icon::UnplugWhite,
        Icon::XWhite,
    ];

    /// Its name in `assets/email/icons/`.
    const fn name(self) -> &'static str {
        match self {
            Icon::BellRingWhite => "bell-ring-white",
            Icon::BoxBlue => "box-blue",
            Icon::BoxGrey => "box-grey",
            Icon::CheckWhite => "check-white",
            Icon::ClockBlue => "clock-blue",
            Icon::CpuWhite => "cpu-white",
            Icon::DatabaseBlue => "database-blue",
            Icon::EyeOffWhite => "eye-off-white",
            Icon::FileBadgeWhite => "file-badge-white",
            Icon::FolderTreeBlue => "folder-tree-blue",
            Icon::HardDriveWhite => "hard-drive-white",
            Icon::HeartCrackWhite => "heart-crack-white",
            Icon::HexagonBlue => "hexagon-blue",
            Icon::LayersBlue => "layers-blue",
            Icon::MemoryStickWhite => "memory-stick-white",
            Icon::PackageWhite => "package-white",
            Icon::PowerOffWhite => "power-off-white",
            Icon::RocketWhite => "rocket-white",
            Icon::RotateCcwBlue => "rotate-ccw-blue",
            Icon::SendWhite => "send-white",
            Icon::ServerBlue => "server-blue",
            Icon::ServerGreen => "server-green",
            Icon::ServerGrey => "server-grey",
            Icon::ServerRed => "server-red",
            Icon::SquareTerminalWhite => "square-terminal-white",
            Icon::TagWhite => "tag-white",
            Icon::UnplugWhite => "unplug-white",
            Icon::XWhite => "x-white",
        }
    }

    /// The `Content-ID` a mail shows it by.
    #[must_use]
    pub fn cid(self) -> String {
        format!("icon-{}@orbyn-forge", self.name())
    }

    /// The PNG, 64 pixels wide and high.
    #[must_use]
    pub const fn png(self) -> &'static [u8] {
        match self {
            Icon::BellRingWhite => include_bytes!("../../../assets/email/icons/bell-ring-white.png"),
            Icon::BoxBlue => include_bytes!("../../../assets/email/icons/box-blue.png"),
            Icon::BoxGrey => include_bytes!("../../../assets/email/icons/box-grey.png"),
            Icon::CheckWhite => include_bytes!("../../../assets/email/icons/check-white.png"),
            Icon::ClockBlue => include_bytes!("../../../assets/email/icons/clock-blue.png"),
            Icon::CpuWhite => include_bytes!("../../../assets/email/icons/cpu-white.png"),
            Icon::DatabaseBlue => include_bytes!("../../../assets/email/icons/database-blue.png"),
            Icon::EyeOffWhite => include_bytes!("../../../assets/email/icons/eye-off-white.png"),
            Icon::FileBadgeWhite => include_bytes!("../../../assets/email/icons/file-badge-white.png"),
            Icon::FolderTreeBlue => include_bytes!("../../../assets/email/icons/folder-tree-blue.png"),
            Icon::HardDriveWhite => include_bytes!("../../../assets/email/icons/hard-drive-white.png"),
            Icon::HeartCrackWhite => include_bytes!("../../../assets/email/icons/heart-crack-white.png"),
            Icon::HexagonBlue => include_bytes!("../../../assets/email/icons/hexagon-blue.png"),
            Icon::LayersBlue => include_bytes!("../../../assets/email/icons/layers-blue.png"),
            Icon::MemoryStickWhite => include_bytes!("../../../assets/email/icons/memory-stick-white.png"),
            Icon::PackageWhite => include_bytes!("../../../assets/email/icons/package-white.png"),
            Icon::PowerOffWhite => include_bytes!("../../../assets/email/icons/power-off-white.png"),
            Icon::RocketWhite => include_bytes!("../../../assets/email/icons/rocket-white.png"),
            Icon::RotateCcwBlue => include_bytes!("../../../assets/email/icons/rotate-ccw-blue.png"),
            Icon::SendWhite => include_bytes!("../../../assets/email/icons/send-white.png"),
            Icon::ServerBlue => include_bytes!("../../../assets/email/icons/server-blue.png"),
            Icon::ServerGreen => include_bytes!("../../../assets/email/icons/server-green.png"),
            Icon::ServerGrey => include_bytes!("../../../assets/email/icons/server-grey.png"),
            Icon::ServerRed => include_bytes!("../../../assets/email/icons/server-red.png"),
            Icon::SquareTerminalWhite => include_bytes!("../../../assets/email/icons/square-terminal-white.png"),
            Icon::TagWhite => include_bytes!("../../../assets/email/icons/tag-white.png"),
            Icon::UnplugWhite => include_bytes!("../../../assets/email/icons/unplug-white.png"),
            Icon::XWhite => include_bytes!("../../../assets/email/icons/x-white.png"),
        }
    }

    /// The icons `html` shows.
    #[must_use]
    pub fn used_in(html: &str) -> Vec<Icon> {
        Self::ALL.into_iter().filter(|i| html.contains(&format!("cid:{}\"", i.cid()))).collect()
    }
}
