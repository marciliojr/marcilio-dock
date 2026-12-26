use std::collections::HashMap;

use crate::config::{InstanceMode, PinnedApp};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientWindow {
    pub id: String,
    pub app_id: String,
    pub title: String,
    pub icon: String,
    pub minimized: bool,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DockItem {
    Single(ClientWindow),
    Group {
        app_id: String,
        windows: Vec<ClientWindow>,
    },
}

impl DockItem {
    pub fn clients(&self) -> Vec<ClientWindow> {
        match self {
            Self::Single(win) => vec![win.clone()],
            Self::Group { windows, .. } => windows.clone(),
        }
    }

    pub fn active(&self) -> bool {
        match self {
            Self::Single(win) => win.active,
            Self::Group { windows, .. } => windows.iter().any(|win| win.active),
        }
    }

    /// No grupo, só fica atenuado quando todas as janelas estão minimizadas.
    pub fn minimized(&self) -> bool {
        match self {
            Self::Single(win) => win.minimized,
            Self::Group { windows, .. } => windows.iter().all(|win| win.minimized),
        }
    }

    pub fn count(&self) -> usize {
        match self {
            Self::Single(_) => 1,
            Self::Group { windows, .. } => windows.len(),
        }
    }
}

#[cfg(test)]
pub fn belongs_to_pinned(window: &ClientWindow, apps: &[PinnedApp]) -> bool {
    apps.iter().any(|app| same_app(app, window))
}

pub fn same_app(app: &PinnedApp, window: &ClientWindow) -> bool {
    if app.is_separator() {
        return false;
    }
    let icon = token(&app.icon);
    let app_id = token(&window.app_id);
    let tail = app_id.rsplit('.').next().unwrap_or(&app_id).to_string();
    let themed = token(&window.icon);
    let exec_hit = app
        .exec
        .split_whitespace()
        .map(token)
        .any(|part| !part.is_empty() && (part == app_id || part == tail || part == themed));
    if exec_hit {
        return true;
    }
    !icon.is_empty() && (icon == themed || icon == app_id || icon == tail)
}

fn token(value: &str) -> String {
    let value = value.trim().to_lowercase();
    let base = value.rsplit(['/', '\\']).next().unwrap_or(&value);
    base.strip_suffix("-symbolic").unwrap_or(base).to_string()
}

/// Janela principal do ícone: a que está ativa, ou a primeira se nenhuma estiver.
pub fn primary_window(windows: &[ClientWindow]) -> Option<&ClientWindow> {
    windows
        .iter()
        .find(|window| window.active)
        .or_else(|| windows.first())
}

pub fn layout_open_windows(windows: &[ClientWindow], mode: InstanceMode) -> Vec<DockItem> {
    match mode {
        InstanceMode::Repeat => windows.iter().cloned().map(DockItem::Single).collect(),
        InstanceMode::Group => group_by_app(windows),
    }
}

fn group_by_app(windows: &[ClientWindow]) -> Vec<DockItem> {
    let mut order = Vec::new();
    let mut groups: HashMap<String, Vec<ClientWindow>> = HashMap::new();
    for win in windows {
        let key = if win.app_id.is_empty() {
            win.id.clone()
        } else {
            win.app_id.clone()
        };
        if !groups.contains_key(&key) {
            order.push(key.clone());
        }
        groups.entry(key).or_default().push(win.clone());
    }

    order
        .into_iter()
        .filter_map(|key| {
            let wins = groups.remove(&key)?;
            if wins.len() == 1 {
                Some(DockItem::Single(wins.into_iter().next()?))
            } else {
                Some(DockItem::Group {
                    app_id: key,
                    windows: wins,
                })
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(id: &str, app: &str, title: &str) -> ClientWindow {
        ClientWindow {
            id: id.into(),
            app_id: app.into(),
            title: title.into(),
            icon: app.into(),
            minimized: false,
            active: false,
        }
    }

    #[test]
    fn group_mode_collapses_the_same_app_id() {
        let windows = vec![
            win("1", "firefox", "A"),
            win("2", "org.kde.dolphin", "Home"),
            win("3", "firefox", "B"),
        ];
        let items = layout_open_windows(&windows, InstanceMode::Group);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].count(), 2);
        assert!(matches!(items[1], DockItem::Single(_)));
    }

    #[test]
    fn primary_window_prefers_the_active_one() {
        let mut first = win("1", "firefox", "A");
        let mut second = win("2", "firefox", "B");
        second.active = true;
        let windows = vec![first.clone(), second.clone()];
        assert_eq!(primary_window(&windows).map(|window| window.id.as_str()), Some("2"));
        first.active = false;
        second.active = false;
        let windows = vec![first, second];
        assert_eq!(primary_window(&windows).map(|window| window.id.as_str()), Some("1"));
        assert!(primary_window(&[]).is_none());
    }

    #[test]
    fn a_pinned_launcher_matches_its_open_window() {
        let dolphin = PinnedApp {
            name: "Dolphin".into(),
            icon: "system-file-manager".into(),
            exec: "dolphin".into(),
            separator: false,
        };
        let window = win("1", "org.kde.dolphin", "Home");
        assert!(same_app(&dolphin, &window));
        let other = win("2", "firefox", "Web");
        assert!(!belongs_to_pinned(&other, &[dolphin]));
    }

    #[test]
    fn repeat_mode_keeps_one_icon_per_window() {
        let windows = vec![win("1", "firefox", "A"), win("2", "firefox", "B")];
        let items = layout_open_windows(&windows, InstanceMode::Repeat);
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|item| matches!(item, DockItem::Single(_))));
    }
}
