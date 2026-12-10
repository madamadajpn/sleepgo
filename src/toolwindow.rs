//! Tool windows and where their stripe buttons live, as in GoLand's New UI.

use crate::icons::Icon;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolWindow {
    Project,
    Commit,
    Structure,
    Bookmarks,
    Run,
    Debug,
    Problems,
    Terminal,
    Git,
    Find,
    Todo,
    Database,
    Docker,
    Kubernetes,
    HttpClient,
    AiChat,
    Profiler,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Left,
    Bottom,
    Right,
}

/// Left stripe, top group (left panel).
pub const LEFT_TOP: [ToolWindow; 4] = [ToolWindow::Project, ToolWindow::Commit, ToolWindow::Structure, ToolWindow::Bookmarks];
/// Left stripe, bottom group (bottom panel).
pub const LEFT_BOTTOM: [ToolWindow; 7] =
    [ToolWindow::Run, ToolWindow::Debug, ToolWindow::Problems, ToolWindow::Terminal, ToolWindow::Git, ToolWindow::Find, ToolWindow::Todo];
/// Right stripe (right panel).
pub const RIGHT: [ToolWindow; 6] =
    [ToolWindow::AiChat, ToolWindow::Database, ToolWindow::Docker, ToolWindow::Kubernetes, ToolWindow::HttpClient, ToolWindow::Profiler];

impl ToolWindow {
    pub fn side(self) -> Side {
        if LEFT_TOP.contains(&self) {
            Side::Left
        } else if RIGHT.contains(&self) {
            Side::Right
        } else {
            Side::Bottom
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            ToolWindow::Project => "Project",
            ToolWindow::Commit => "Commit",
            ToolWindow::Structure => "Structure",
            ToolWindow::Bookmarks => "Bookmarks",
            ToolWindow::Run => "Run",
            ToolWindow::Debug => "Debug",
            ToolWindow::Problems => "Problems",
            ToolWindow::Terminal => "Terminal",
            ToolWindow::Git => "Git",
            ToolWindow::Find => "Find",
            ToolWindow::Todo => "TODO",
            ToolWindow::Database => "Database",
            ToolWindow::Docker => "Services (Docker)",
            ToolWindow::Kubernetes => "Kubernetes",
            ToolWindow::HttpClient => "HTTP Client",
            ToolWindow::AiChat => "AI Chat",
            ToolWindow::Profiler => "Profiler",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            ToolWindow::Project => Icon::Project,
            ToolWindow::Commit => Icon::Commit,
            ToolWindow::Structure => Icon::Structure,
            ToolWindow::Bookmarks => Icon::Bookmarks,
            ToolWindow::Run => Icon::ToolRun,
            ToolWindow::Debug => Icon::ToolDebug,
            ToolWindow::Problems => Icon::Problems,
            ToolWindow::Terminal => Icon::Terminal,
            ToolWindow::Git => Icon::Git,
            ToolWindow::Find => Icon::Find,
            ToolWindow::Todo => Icon::Todo,
            ToolWindow::Database => Icon::Database,
            ToolWindow::Docker => Icon::Docker,
            ToolWindow::Kubernetes => Icon::Kubernetes,
            ToolWindow::HttpClient => Icon::HttpClient,
            ToolWindow::AiChat => Icon::AiChat,
            ToolWindow::Profiler => Icon::Profiler,
        }
    }
}
