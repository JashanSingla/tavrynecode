//! Chat history: the item stream, saved conversations and sidebar grouping.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::usage::UsageReport;
use crate::util;

/// One thing in the transcript.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Item {
    /// A message the user sent.
    User(String),
    /// Assistant prose.
    Text(String),
    /// Assistant reasoning, shown folded.
    Thought(String),
    /// A tool call and its latest status.
    Tool {
        id: String,
        title: String,
        status: String,
        kind: String,
    },
    /// The agent's plan: `(step, status)`.
    Plan(Vec<(String, String)>),
    /// A local notice; `true` marks it as an error.
    Note(String, bool),
    /// A change of branch, folder or worktree.
    Branch(String),
    /// Usage numbers from `/usage` or a live update.
    Usage(UsageReport),
    /// An attached image.
    Image { path: String, name: String },
    /// A file diff.
    Diff { path: String, text: String },
}

impl Item {
    pub fn user(text: impl Into<String>) -> Item {
        Item::User(text.into())
    }

    pub fn text(text: impl Into<String>) -> Item {
        Item::Text(text.into())
    }

    pub fn note(text: impl Into<String>, error: bool) -> Item {
        Item::Note(text.into(), error)
    }

    pub fn is_user(&self) -> bool {
        matches!(self, Item::User(_))
    }

    /// The prose of a user, assistant or thought item.
    pub fn prose(&self) -> Option<&str> {
        match self {
            Item::User(text) | Item::Text(text) | Item::Thought(text) => Some(text),
            _ => None,
        }
    }
}

/// A saved conversation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chat {
    pub id: u64,
    pub title: String,
    /// The user picked the title, so it is never derived from messages.
    pub renamed: bool,
    /// Last activity, in milliseconds since the Unix epoch.
    pub updated: u64,
    pub messages: Vec<Item>,
    pub archived: bool,
    /// Never auto-archive this chat.
    pub keep: bool,
    pub folder: Option<String>,
    pub agent: Option<String>,
    pub account: Option<String>,
    pub session: Option<String>,
    pub pinned: bool,
}

impl Chat {
    pub fn new(id: u64, title: impl Into<String>, updated: u64) -> Self {
        Self {
            id,
            title: title.into(),
            updated,
            ..Default::default()
        }
    }

    /// The first user message's first line, shortened to 60 characters.
    pub fn title_from(messages: &[Item]) -> String {
        let raw = messages
            .iter()
            .find_map(|item| match item {
                Item::User(text) if !text.trim().is_empty() => Some(text.as_str()),
                _ => None,
            })
            .unwrap_or("");
        let line = raw
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("");
        let mut title: String = line.chars().take(60).collect();
        if line.chars().count() > 60 {
            title = title.trim_end().to_string();
        }
        if title.is_empty() {
            "New chat".to_string()
        } else {
            title
        }
    }
}

/// A short transcript for carrying context into a new agent session.
pub fn transcript(items: &[Item]) -> String {
    let mut lines: Vec<String> = items
        .iter()
        .filter_map(|item| match item {
            Item::User(text) => Some(format!("User: {}", take_chars(text, 2_000))),
            Item::Text(text) if !text.trim().is_empty() => {
                Some(format!("Assistant: {}", take_chars(text, 2_000)))
            }
            _ => None,
        })
        .collect();
    let count = lines.len();
    lines.drain(..count.saturating_sub(20));
    lines.join("\n\n")
}

fn take_chars(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

/// How the history sidebar groups chats.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatView {
    #[default]
    Date,
    Recent,
    Folder,
    Agent,
    Working,
    Archived,
}

impl ChatView {
    pub const ALL: [ChatView; 6] = [
        ChatView::Date,
        ChatView::Recent,
        ChatView::Folder,
        ChatView::Agent,
        ChatView::Working,
        ChatView::Archived,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ChatView::Date => "By date",
            ChatView::Recent => "Most recent",
            ChatView::Folder => "By folder",
            ChatView::Agent => "By agent",
            ChatView::Working => "Working now",
            ChatView::Archived => "Archived",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            ChatView::Date => "date",
            ChatView::Recent => "recent",
            ChatView::Folder => "folder",
            ChatView::Agent => "agent",
            ChatView::Working => "working",
            ChatView::Archived => "archived",
        }
    }

    pub fn from_id(id: &str) -> ChatView {
        ChatView::ALL
            .into_iter()
            .find(|view| view.id() == id)
            .unwrap_or_default()
    }
}

/// Group heading and the indices (into the input slice) under it.
pub type Groups = Vec<(String, Vec<usize>)>;

/// Group chats for the sidebar.
///
/// Working chats always lead, then pinned chats, then the view's own key.
/// `busy_ids` are chat ids with a live agent turn; `today_start_ms` is local
/// midnight, used only by [`ChatView::Date`].
pub fn group_chats(
    chats: &[Chat],
    view: ChatView,
    busy_ids: &[u64],
    _now_ms: u64,
    today_start_ms: u64,
) -> Groups {
    let mut indices: Vec<usize> = (0..chats.len())
        .filter(|&index| {
            let chat = &chats[index];
            match view {
                ChatView::Archived => chat.archived,
                ChatView::Working => busy_ids.contains(&chat.id),
                _ => !chat.archived || busy_ids.contains(&chat.id),
            }
        })
        .collect();
    indices.sort_by_key(|&index| {
        let chat = &chats[index];
        (
            !busy_ids.contains(&chat.id),
            !chat.pinned,
            std::cmp::Reverse(chat.updated),
        )
    });
    let mut groups: Groups = Vec::new();
    for index in indices {
        let chat = &chats[index];
        let key = match view {
            ChatView::Recent | ChatView::Working | ChatView::Archived => String::new(),
            _ if busy_ids.contains(&chat.id) => "Working now".to_string(),
            _ if chat.pinned => "Pinned".to_string(),
            ChatView::Date => recency(chat.updated, today_start_ms).label().to_string(),
            ChatView::Folder => chat
                .folder
                .as_deref()
                .map(folder_name)
                .unwrap_or_else(|| "No folder".to_string()),
            ChatView::Agent => chat
                .agent
                .as_deref()
                .map(crate::catalog::display_name)
                .unwrap_or_else(|| "Unknown agent".to_string()),
        };
        match groups.iter_mut().find(|(name, _)| *name == key) {
            Some((_, members)) => members.push(index),
            None => groups.push((key, vec![index])),
        }
    }
    if view == ChatView::Date {
        let rank = |key: &str| match key {
            "Working now" => 0,
            "Pinned" => 1,
            "Today" => 2,
            "This week" => 3,
            "Yesterday" => 4,
            _ => 5,
        };
        groups.sort_by_key(|(key, _)| rank(key));
    }
    groups
}

/// Which recent bucket a timestamp falls in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recency {
    Today,
    Yesterday,
    ThisWeek,
    Earlier,
}

impl Recency {
    pub fn label(self) -> &'static str {
        match self {
            Recency::Today => "Today",
            Recency::Yesterday => "Yesterday",
            Recency::ThisWeek => "This week",
            Recency::Earlier => "Earlier",
        }
    }

    pub fn of_heading(heading: &str) -> Option<Recency> {
        [
            Recency::Today,
            Recency::Yesterday,
            Recency::ThisWeek,
            Recency::Earlier,
        ]
        .into_iter()
        .find(|recency| recency.label() == heading)
    }
}

pub fn recency(updated: u64, today_start: u64) -> Recency {
    const DAY: u64 = 86_400_000;
    if updated >= today_start {
        Recency::Today
    } else if updated >= today_start.saturating_sub(DAY) {
        Recency::Yesterday
    } else if updated >= today_start.saturating_sub(6 * DAY) {
        Recency::ThisWeek
    } else {
        Recency::Earlier
    }
}

/// Hide chats that are neither working, pinned nor open.
pub fn compact(
    groups: Groups,
    chats: &[Chat],
    busy_ids: &[u64],
    open_id: Option<u64>,
) -> (Groups, usize) {
    let mut hidden = 0;
    let mut out: Groups = Vec::new();
    for (key, indices) in groups {
        let keep: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|&index| {
                let chat = &chats[index];
                busy_ids.contains(&chat.id) || chat.pinned || Some(chat.id) == open_id
            })
            .collect();
        hidden += indices.len() - keep.len();
        if !keep.is_empty() {
            out.push((key, keep));
        }
    }
    (out, hidden)
}

/// The last path component of a folder, ignoring trailing separators.
pub fn folder_name(path: &str) -> String {
    let trimmed = path.trim_end_matches(['/', '\\']);
    trimmed
        .rsplit(['/', '\\'])
        .next()
        .filter(|part| !part.is_empty())
        .unwrap_or(trimmed)
        .to_string()
}

/// Archive stale chats, unless kept, pinned, already archived or open.
pub fn auto_archive(chats: &mut [Chat], now: u64, keep_id: Option<u64>) -> bool {
    const DAY: u64 = 86_400_000;
    let limit = AUTO_ARCHIVE_DAYS * DAY;
    let mut moved = false;
    for chat in chats.iter_mut() {
        if !chat.archived
            && !chat.keep
            && !chat.pinned
            && Some(chat.id) != keep_id
            && now.saturating_sub(chat.updated) > limit
        {
            chat.archived = true;
            moved = true;
        }
    }
    moved
}

/// Days of inactivity before a chat is archived.
pub const AUTO_ARCHIVE_DAYS: u64 = 7;

/// Loaded chat history plus its save path.
pub struct ChatStore {
    path: PathBuf,
    chats: Vec<Chat>,
    max: usize,
}

impl ChatStore {
    pub const DEFAULT_MAX: usize = 200;

    /// Load `path`; a missing or unreadable file starts empty.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        match Self::load(&path) {
            Ok(store) => store,
            Err(_) => Self {
                path,
                chats: Vec::new(),
                max: Self::DEFAULT_MAX,
            },
        }
    }

    /// Load from `path`, keeping IO errors.
    pub fn load(path: impl Into<PathBuf>) -> io::Result<Self> {
        let path = path.into();
        let mut store = Self {
            chats: util::read_json::<Vec<Chat>>(&path)?.unwrap_or_default(),
            path,
            max: Self::DEFAULT_MAX,
        };
        store.truncate();
        Ok(store)
    }

    pub fn with_max(mut self, max: usize) -> Self {
        self.max = max.max(1);
        self.truncate();
        self
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Move the store to another file (the next save writes there).
    pub fn set_path(&mut self, path: impl Into<PathBuf>) {
        self.path = path.into();
    }

    pub fn len(&self) -> usize {
        self.chats.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chats.is_empty()
    }

    pub fn chats(&self) -> &[Chat] {
        &self.chats
    }

    pub fn chats_mut(&mut self) -> &mut Vec<Chat> {
        &mut self.chats
    }

    pub fn into_chats(self) -> Vec<Chat> {
        self.chats
    }

    pub fn get(&self, id: u64) -> Option<&Chat> {
        self.chats.iter().find(|chat| chat.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Chat> {
        self.chats.iter_mut().find(|chat| chat.id == id)
    }

    /// Atomically write the history as pretty JSON.
    pub fn save(&self) -> io::Result<()> {
        util::write_json(&self.path, &self.chats)
    }

    fn save_quietly(&self) {
        let _ = self.save();
    }

    fn truncate(&mut self) {
        self.chats.truncate(self.max.max(1));
    }

    fn unique_id(&self) -> u64 {
        let mut id = util::now_ms().max(1);
        while self.chats.iter().any(|chat| chat.id == id) {
            id = id.saturating_add(1);
        }
        id
    }

    /// Add an empty chat titled `title` and return its id.
    pub fn create(&mut self, title: &str) -> u64 {
        let id = self.unique_id();
        let now = util::now_ms();
        self.chats.insert(
            0,
            Chat {
                id,
                title: title.trim().to_string(),
                updated: now,
                ..Default::default()
            },
        );
        self.truncate();
        self.save_quietly();
        id
    }

    /// Insert or replace `chat`, moving it to the top.
    pub fn upsert(&mut self, mut chat: Chat) -> u64 {
        if chat.id == 0 {
            chat.id = self.unique_id();
        }
        let id = chat.id;
        self.chats.retain(|other| other.id != id);
        self.chats.insert(0, chat);
        self.truncate();
        self.save_quietly();
        id
    }

    /// Mark a chat as touched now and move it to the top.
    pub fn touch(&mut self, id: u64) -> bool {
        let Some(position) = self.chats.iter().position(|chat| chat.id == id) else {
            return false;
        };
        let mut chat = self.chats.remove(position);
        chat.updated = util::now_ms();
        self.chats.insert(0, chat);
        self.save_quietly();
        true
    }

    /// Replace a chat's transcript, re-derive its title unless renamed, touch it.
    pub fn save_chat(&mut self, id: u64, messages: Vec<Item>) -> bool {
        let Some(position) = self.chats.iter().position(|chat| chat.id == id) else {
            return false;
        };
        if self.chats[position].messages == messages {
            return false;
        }
        let mut chat = self.chats.remove(position);
        chat.messages = messages;
        if !chat.renamed {
            chat.title = Chat::title_from(&chat.messages);
        }
        chat.updated = util::now_ms();
        self.chats.insert(0, chat);
        self.truncate();
        self.save_quietly();
        true
    }

    /// Store the agent session id so a later run can resume it.
    pub fn set_session(&mut self, id: u64, session: Option<String>) -> bool {
        self.update(id, |chat| {
            if chat.session == session {
                false
            } else {
                chat.session = session;
                true
            }
        })
    }

    /// Give a chat a user-chosen title.
    pub fn rename(&mut self, id: u64, title: &str) -> bool {
        let title = title.trim();
        if title.is_empty() {
            return false;
        }
        self.update(id, |chat| {
            if chat.title == title && chat.renamed {
                false
            } else {
                chat.title = title.to_string();
                chat.renamed = true;
                true
            }
        })
    }

    pub fn archive(&mut self, id: u64, archived: bool) -> bool {
        self.update(id, |chat| {
            if chat.archived == archived {
                false
            } else {
                chat.archived = archived;
                true
            }
        })
    }

    pub fn pin(&mut self, id: u64, pinned: bool) -> bool {
        self.update(id, |chat| {
            if chat.pinned == pinned {
                false
            } else {
                chat.pinned = pinned;
                true
            }
        })
    }

    pub fn keep(&mut self, id: u64, keep: bool) -> bool {
        self.update(id, |chat| {
            if chat.keep == keep {
                false
            } else {
                chat.keep = keep;
                true
            }
        })
    }

    pub fn delete(&mut self, id: u64) -> bool {
        let before = self.chats.len();
        self.chats.retain(|chat| chat.id != id);
        let removed = self.chats.len() != before;
        if removed {
            self.save_quietly();
        }
        removed
    }

    /// Delete every saved chat.
    pub fn clear(&mut self) {
        self.chats.clear();
        self.save_quietly();
    }

    /// Archive stale chats; returns whether anything moved.
    pub fn auto_archive(&mut self, now: u64) -> bool {
        if auto_archive(&mut self.chats, now, None) {
            self.save_quietly();
            true
        } else {
            false
        }
    }

    fn update(&mut self, id: u64, edit: impl FnOnce(&mut Chat) -> bool) -> bool {
        let Some(chat) = self.chats.iter_mut().find(|chat| chat.id == id) else {
            return false;
        };
        let changed = edit(chat);
        if changed {
            self.save_quietly();
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::{Chat, ChatStore, ChatView, Item, Recency, auto_archive, group_chats, recency};

    const DAY: u64 = 86_400_000;

    fn chat(id: u64, updated: u64) -> Chat {
        Chat::new(id, format!("c{id}"), updated)
    }

    #[test]
    fn date_groups_put_working_first() {
        let today = 100 * DAY;
        let history = vec![
            chat(1, today + 5),
            chat(2, today - DAY / 2),
            chat(3, today - 3 * DAY),
            chat(4, today - 30 * DAY),
            chat(5, today - 2 * DAY),
        ];
        let groups = group_chats(&history, ChatView::Date, &[3], today + 10, today);
        let names: Vec<&str> = groups.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(
            names,
            ["Working now", "Today", "This week", "Yesterday", "Earlier"]
        );
        assert_eq!(groups[0].1, vec![2]);
        assert_eq!(groups[2].1, vec![4]);
        assert_eq!(groups[3].1, vec![1]);
    }

    #[test]
    fn pinned_chats_lead_and_compact_keeps_them() {
        let today = 100 * DAY;
        let mut history = vec![
            chat(1, today + 5),
            chat(2, today - 30 * DAY),
            chat(3, today - 3 * DAY),
            chat(4, today + 1),
        ];
        history[1].pinned = true;
        let groups = group_chats(&history, ChatView::Date, &[4], today + 10, today);
        let names: Vec<&str> = groups.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(names, ["Working now", "Pinned", "Today", "This week"]);
        let (kept_groups, hidden) = super::compact(groups, &history, &[4], Some(3));
        let kept: Vec<usize> = kept_groups
            .iter()
            .flat_map(|(_, members)| members.clone())
            .collect();
        assert_eq!(kept, vec![3, 1, 2]);
        assert_eq!(hidden, 1);
        assert!(!auto_archive(&mut history[1..2], today, None));
        assert_eq!(recency(today - DAY / 2, today), Recency::Yesterday);
        assert_eq!(Recency::of_heading("This week"), Some(Recency::ThisWeek));
        assert_eq!(ChatView::from_id("folder"), ChatView::Folder);
        assert_eq!(ChatView::from_id("bogus"), ChatView::Date);
    }

    #[test]
    fn archive_is_its_own_view() {
        let mut history = vec![chat(1, 10 * DAY), chat(2, 1 * DAY), chat(3, 2 * DAY)];
        history[2].keep = true;
        assert!(auto_archive(&mut history, 10 * DAY + 1, None));
        assert!(!history[0].archived && history[1].archived && !history[2].archived);
        let recent = group_chats(&history, ChatView::Recent, &[], 0, 0);
        assert_eq!(recent, vec![(String::new(), vec![0, 2])]);
        assert_eq!(
            group_chats(&history, ChatView::Archived, &[], 0, 0),
            vec![(String::new(), vec![1])]
        );
        assert!(!auto_archive(&mut history, 10 * DAY + 1, None));
    }

    #[test]
    fn folders_group_by_their_last_part() {
        let mut history = vec![chat(1, 3), chat(2, 2), chat(3, 1)];
        history[0].folder = Some(r"C:\work\api".into());
        history[1].folder = Some("/home/me/web/".into());
        history[2].folder = Some(r"C:\work\api".into());
        let groups = group_chats(&history, ChatView::Folder, &[], 0, 0);
        assert_eq!(
            groups,
            vec![
                ("api".to_string(), vec![0, 2]),
                ("web".to_string(), vec![1])
            ]
        );
    }

    #[test]
    fn agents_group_by_display_name() {
        let mut history = vec![chat(1, 3), chat(2, 2), chat(3, 1)];
        history[0].agent = Some("opencode-v2".into());
        history[1].agent = Some("claude-acp".into());
        history[2].agent = Some("opencode-v2".into());
        let groups = group_chats(&history, ChatView::Agent, &[], 0, 0);
        assert_eq!(
            groups,
            vec![
                ("OpenCode 2".to_string(), vec![0, 2]),
                ("Claude Agent".to_string(), vec![1])
            ]
        );
    }

    #[test]
    fn several_chats_work_at_once() {
        let today = 100 * DAY;
        let mut history = vec![
            chat(1, today + 3),
            chat(2, today + 2),
            chat(3, today - 20 * DAY),
            chat(4, today + 1),
        ];
        history[2].archived = true;
        let groups = group_chats(&history, ChatView::Date, &[2, 3], today + 10, today);
        assert_eq!(groups[0], ("Working now".to_string(), vec![1, 2]));
        assert_eq!(groups[1], ("Today".to_string(), vec![0, 3]));
        assert_eq!(
            group_chats(&history, ChatView::Working, &[2, 3], 0, 0),
            vec![(String::new(), vec![1, 2])]
        );
        assert_eq!(
            group_chats(&history, ChatView::Working, &[], 0, 0),
            Vec::new()
        );
    }

    #[test]
    fn titles_come_from_the_first_user_message() {
        let messages = vec![
            Item::Text("hello".into()),
            Item::User("  Fix the parser\nand the tests  ".into()),
        ];
        assert_eq!(Chat::title_from(&messages), "Fix the parser");
        let long = vec![Item::User("x".repeat(120))];
        assert_eq!(Chat::title_from(&long).chars().count(), 60);
        assert_eq!(Chat::title_from(&[]), "New chat");
    }

    #[test]
    fn store_roundtrip_and_mutations() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("agent-history.json");
        let mut store = ChatStore::new(&path);
        assert!(store.is_empty());

        let id = store.create("New chat");
        assert_eq!(store.get(id).unwrap().title, "New chat");
        assert!(store.save_chat(
            id,
            vec![
                Item::User("Build the store".into()),
                Item::Text("Done".into()),
            ]
        ));
        assert_eq!(store.get(id).unwrap().title, "Build the store");
        assert!(store.rename(id, "History"));
        assert!(!store.rename(id, "  "));
        assert!(store.pin(id, true));
        assert!(store.archive(id, true));
        assert!(store.set_session(id, Some("s-1".into())));
        store.touch(id);
        store.save().unwrap();

        let back = ChatStore::load(&path).unwrap();
        let saved = back.get(id).unwrap();
        assert_eq!(saved.title, "History");
        assert!(saved.renamed && saved.pinned && saved.archived);
        assert_eq!(saved.session.as_deref(), Some("s-1"));
        assert_eq!(saved.messages.len(), 2);
        assert_eq!(back.chats()[0].id, id);

        let names: Vec<String> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["agent-history.json"]);

        assert!(back.get(id).is_some());
        let mut store = back;
        assert!(store.delete(id));
        assert!(store.is_empty());
        assert!(ChatStore::load(&path).unwrap().is_empty());

        let a = store.create("a");
        let b = store.create("b");
        store.clear();
        assert!(store.is_empty());
        assert!(ChatStore::load(&path).unwrap().is_empty());
        let _ = (a, b);
    }

    #[test]
    fn missing_history_loads_empty_and_upsert_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");
        let store = ChatStore::load(&path).unwrap();
        assert!(store.is_empty());

        let mut store = ChatStore::new(&path);
        let mut first = chat(7, 5);
        first.title = "one".into();
        assert_eq!(store.upsert(first), 7);
        let mut second = chat(7, 9);
        second.title = "two".into();
        assert_eq!(store.upsert(second), 7);
        assert_eq!(store.len(), 1);
        assert_eq!(store.get(7).unwrap().title, "two");
        assert!(!store.delete(99));
    }

    #[test]
    fn store_truncates_to_its_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");
        let mut store = ChatStore::new(&path).with_max(2);
        for n in 0..5 {
            store.create(&format!("chat {n}"));
        }
        assert_eq!(store.len(), 2);
        assert_eq!(store.chats()[0].title, "chat 4");
    }
}
