use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::item::PrState;
use crate::{Error, Result};

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub poll_interval_secs: u64,
    /// Nerd Font state icons in the `state` column; set false for plain
    /// terminals — the column falls back to a colored dot.
    pub icons: bool,
    pub db_path: PathBuf,
    pub sections: Vec<Section>,
    pub theme: Theme,
    pub keybindings: Keybindings,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            poll_interval_secs: 300,
            icons: true,
            db_path: default_db_path(),
            sections: default_sections(),
            theme: Theme::default(),
            keybindings: Keybindings::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub title: String,
    /// GitHub search query source. Optional since a section may instead
    /// enumerate `repos` directly.
    pub query: Option<String>,
    /// Direct-enumeration source: open PRs of these `owner/name` repos.
    #[serde(default)]
    pub repos: Vec<String>,
    #[serde(default = "default_columns")]
    pub columns: Vec<Column>,
    #[serde(default)]
    pub filter: SectionFilter,
    #[serde(default)]
    pub sort: SortKey,
    /// Lower bound on `updatedAt` for PRs picked up by the `repos`
    /// enumeration, in days back from now. Omitted = 30; 0 = unlimited.
    /// Does not apply to `query` results (use `updated:>=` there).
    #[serde(default)]
    pub repos_updated_within_days: Option<u32>,
    /// Kinds of PRs to hide, whatever the source or filter.
    #[serde(default)]
    pub exclude: Vec<Exclude>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Exclude {
    Drafts,
}

impl Exclude {
    pub fn matches(self, state: PrState) -> bool {
        match self {
            Exclude::Drafts => state == PrState::Draft,
        }
    }
}

/// Default `repos` enumeration window when the config omits it.
pub const DEFAULT_REPOS_WINDOW_DAYS: u32 = 30;

/// Upper bound keeping `now - days` inside `time`'s supported range.
pub const MAX_REPOS_WINDOW_DAYS: u32 = 36_500;

impl Section {
    /// Effective repos-enumeration window in days; `None` = unlimited.
    pub fn repos_window_days(&self) -> Option<u32> {
        match self.repos_updated_within_days {
            None => Some(DEFAULT_REPOS_WINDOW_DAYS),
            Some(0) => None,
            Some(n) => Some(n),
        }
    }
}

/// Per-section sort timestamp: PR last update (default) or item creation
/// (comment creation for comment items, PR creation otherwise).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortKey {
    #[default]
    Updated,
    Created,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Column {
    State,
    Repo,
    Number,
    Title,
    Author,
    Comment,
    Updated,
    Created,
}

/// Per-section filter. Deserialized via `FilterSpec` so unknown/misplaced
/// keys inside `filter = { ... }` are config errors (serde's internally
/// tagged enums do not support deny_unknown_fields).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(try_from = "FilterSpec")]
pub enum SectionFilter {
    #[default]
    None,
    CommentMention {
        extra_patterns: Vec<String>,
        include_own: bool,
    },
    ReviewRequested,
    Command {
        command: String,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FilterSpec {
    #[serde(rename = "type")]
    kind: String,
    extra_patterns: Option<Vec<String>>,
    include_own: Option<bool>,
    command: Option<String>,
}

impl TryFrom<FilterSpec> for SectionFilter {
    type Error = String;

    fn try_from(spec: FilterSpec) -> std::result::Result<Self, String> {
        match spec.kind.as_str() {
            "none" => {
                if spec.extra_patterns.is_some()
                    || spec.command.is_some()
                    || spec.include_own.is_some()
                {
                    return Err("filter type \"none\" takes no other keys".into());
                }
                Ok(SectionFilter::None)
            }
            "comment-mention" => {
                if spec.command.is_some() {
                    return Err("filter type \"comment-mention\" does not take `command`".into());
                }
                Ok(SectionFilter::CommentMention {
                    extra_patterns: spec.extra_patterns.unwrap_or_default(),
                    include_own: spec.include_own.unwrap_or(false),
                })
            }
            "review-requested" => {
                if spec.extra_patterns.is_some()
                    || spec.command.is_some()
                    || spec.include_own.is_some()
                {
                    return Err("filter type \"review-requested\" takes no other keys".into());
                }
                Ok(SectionFilter::ReviewRequested)
            }
            "command" => {
                if spec.extra_patterns.is_some() {
                    return Err("filter type \"command\" does not take `extra_patterns`".into());
                }
                if spec.include_own.is_some() {
                    return Err("filter type \"command\" does not take `include_own`".into());
                }
                let command = spec
                    .command
                    .ok_or_else(|| "filter type \"command\" requires `command`".to_string())?;
                Ok(SectionFilter::Command { command })
            }
            other => Err(format!(
                "unknown filter type {other:?} (expected \"none\", \"comment-mention\", \"review-requested\", or \"command\")"
            )),
        }
    }
}

/// ratatui named color (lowercase in config) or "#rrggbb".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeColor {
    Named(NamedColor),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedColor {
    Black,
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    Gray,
    DarkGray,
    LightRed,
    LightGreen,
    LightYellow,
    LightBlue,
    LightMagenta,
    LightCyan,
    White,
}

impl std::str::FromStr for ThemeColor {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, String> {
        if let Some(hex) = s.strip_prefix('#') {
            if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
                let r = u8::from_str_radix(&hex[0..2], 16).expect("checked hex");
                let g = u8::from_str_radix(&hex[2..4], 16).expect("checked hex");
                let b = u8::from_str_radix(&hex[4..6], 16).expect("checked hex");
                return Ok(ThemeColor::Rgb(r, g, b));
            }
            return Err(format!("invalid color {s:?}: expected #rrggbb"));
        }
        use NamedColor::*;
        let named = match s {
            "black" => Black,
            "red" => Red,
            "green" => Green,
            "yellow" => Yellow,
            "blue" => Blue,
            "magenta" => Magenta,
            "cyan" => Cyan,
            "gray" => Gray,
            "darkgray" => DarkGray,
            "lightred" => LightRed,
            "lightgreen" => LightGreen,
            "lightyellow" => LightYellow,
            "lightblue" => LightBlue,
            "lightmagenta" => LightMagenta,
            "lightcyan" => LightCyan,
            "white" => White,
            _ => return Err(format!("unknown color {s:?}")),
        };
        Ok(ThemeColor::Named(named))
    }
}

impl<'de> serde::Deserialize<'de> for ThemeColor {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub tab_active: ThemeColor,
    pub tab_inactive: ThemeColor,
    pub border: ThemeColor,
    pub selection_bg: ThemeColor,
    pub selection_fg: ThemeColor,
    pub table_header: ThemeColor,
    pub status_bar: ThemeColor,
    pub pr_number: ThemeColor,
    pub author: ThemeColor,
    pub time: ThemeColor,
    /// De-emphasized text: repo/comment columns, empty-state placeholder.
    pub faint: ThemeColor,
    pub state_open: ThemeColor,
    pub state_draft: ThemeColor,
    pub state_merged: ThemeColor,
    pub state_closed: ThemeColor,
}

impl Default for Theme {
    // catppuccin mocha
    fn default() -> Self {
        Self {
            tab_active: ThemeColor::Rgb(0xcb, 0xa6, 0xf7), // mauve
            tab_inactive: ThemeColor::Rgb(0x6c, 0x70, 0x86), // overlay0
            border: ThemeColor::Rgb(0x45, 0x47, 0x5a),     // surface1
            selection_bg: ThemeColor::Rgb(0x31, 0x32, 0x44), // surface0
            selection_fg: ThemeColor::Rgb(0xcd, 0xd6, 0xf4), // text
            table_header: ThemeColor::Rgb(0xb4, 0xbe, 0xfe), // lavender
            status_bar: ThemeColor::Rgb(0x6c, 0x70, 0x86), // overlay0
            pr_number: ThemeColor::Rgb(0x89, 0xb4, 0xfa),  // blue
            author: ThemeColor::Rgb(0xf5, 0xc2, 0xe7),     // pink
            time: ThemeColor::Rgb(0x7f, 0x84, 0x9c),       // overlay1
            faint: ThemeColor::Rgb(0x6c, 0x70, 0x86),      // overlay0
            state_open: ThemeColor::Rgb(0xa6, 0xe3, 0xa1), // green
            state_draft: ThemeColor::Rgb(0x6c, 0x70, 0x86), // overlay0
            state_merged: ThemeColor::Rgb(0xcb, 0xa6, 0xf7), // mauve
            state_closed: ThemeColor::Rgb(0xf3, 0x8b, 0xa8), // red
        }
    }
}

/// A key a config action can be bound to: a single character or a named
/// special key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeySpec {
    Char(char),
    Tab,
    BackTab,
    Enter,
    Up,
    Down,
    Left,
    Right,
    Esc,
}

impl std::str::FromStr for KeySpec {
    type Err = String;

    fn from_str(s: &str) -> std::result::Result<Self, String> {
        match s {
            "tab" => Ok(KeySpec::Tab),
            "backtab" => Ok(KeySpec::BackTab),
            "enter" => Ok(KeySpec::Enter),
            "up" => Ok(KeySpec::Up),
            "down" => Ok(KeySpec::Down),
            "left" => Ok(KeySpec::Left),
            "right" => Ok(KeySpec::Right),
            "esc" => Ok(KeySpec::Esc),
            _ => {
                let mut chars = s.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) => Ok(KeySpec::Char(c)),
                    _ => Err(format!(
                        "invalid key {s:?}: expected one character or tab/backtab/enter/up/down/left/right/esc"
                    )),
                }
            }
        }
    }
}

impl std::fmt::Display for KeySpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            KeySpec::Char(c) => write!(f, "{c}"),
            KeySpec::Tab => write!(f, "tab"),
            KeySpec::BackTab => write!(f, "backtab"),
            KeySpec::Enter => write!(f, "enter"),
            KeySpec::Up => write!(f, "up"),
            KeySpec::Down => write!(f, "down"),
            KeySpec::Left => write!(f, "left"),
            KeySpec::Right => write!(f, "right"),
            KeySpec::Esc => write!(f, "esc"),
        }
    }
}

impl<'de> serde::Deserialize<'de> for KeySpec {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// One config action's keys. Accepts a single key string or a non-empty
/// array of key strings, so `open = "o"` and `down = ["down", "j"]` both work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyBinding(pub Vec<KeySpec>);

impl<'de> serde::Deserialize<'de> for KeyBinding {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = KeyBinding;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a key string or a non-empty array of key strings")
            }

            fn visit_str<E: serde::de::Error>(self, s: &str) -> std::result::Result<KeyBinding, E> {
                let spec = s.parse::<KeySpec>().map_err(E::custom)?;
                Ok(KeyBinding(vec![spec]))
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<KeyBinding, A::Error> {
                let mut keys = Vec::new();
                while let Some(s) = seq.next_element::<String>()? {
                    keys.push(s.parse::<KeySpec>().map_err(serde::de::Error::custom)?);
                }
                if keys.is_empty() {
                    return Err(serde::de::Error::custom(
                        "keybinding must have at least one key",
                    ));
                }
                Ok(KeyBinding(keys))
            }
        }
        d.deserialize_any(V)
    }
}

impl std::fmt::Display for KeyBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, spec) in self.0.iter().enumerate() {
            if i > 0 {
                write!(f, "/")?;
            }
            write!(f, "{spec}")?;
        }
        Ok(())
    }
}

impl KeyBinding {
    /// The binding's primary key — the first one listed. A `KeyBinding` is
    /// always non-empty (defaults are non-empty and deserialize rejects `[]`).
    pub fn primary(&self) -> KeySpec {
        self.0[0]
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Keybindings {
    pub up: KeyBinding,
    pub down: KeyBinding,
    pub next_section: KeyBinding,
    pub prev_section: KeyBinding,
    pub open: KeyBinding,
    pub done: KeyBinding,
    pub refresh: KeyBinding,
    pub quit: KeyBinding,
}

impl Default for Keybindings {
    fn default() -> Self {
        Self {
            up: KeyBinding(vec![KeySpec::Up, KeySpec::Char('k')]),
            down: KeyBinding(vec![KeySpec::Down, KeySpec::Char('j')]),
            next_section: KeyBinding(vec![KeySpec::Right, KeySpec::Char('l')]),
            prev_section: KeyBinding(vec![KeySpec::Left, KeySpec::Char('h')]),
            open: KeyBinding(vec![KeySpec::Char('o')]),
            done: KeyBinding(vec![KeySpec::Char('d')]),
            refresh: KeyBinding(vec![KeySpec::Char('r')]),
            quit: KeyBinding(vec![KeySpec::Char('q')]),
        }
    }
}

/// `owner/name` with a conservative charset. Also guarantees the string is
/// safe to inline into a GraphQL query literal (no quotes/backslashes).
fn is_valid_repo(s: &str) -> bool {
    match s.split_once('/') {
        Some((owner, name)) => {
            !owner.is_empty()
                && !name.is_empty()
                && [owner, name].iter().all(|part| {
                    part.chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                })
        }
        None => false,
    }
}

/// Built-in sections used when the config file has no `sections` key.
/// Reproduces the pre-config behavior (merge requests + review requests).
fn default_sections() -> Vec<Section> {
    vec![
        Section {
            title: "Merge Requests".into(),
            query: Some("is:pr is:open mentions:@me".into()),
            repos: Vec::new(),
            columns: vec![
                Column::State,
                Column::Repo,
                Column::Number,
                Column::Title,
                Column::Author,
                Column::Comment,
                Column::Updated,
            ],
            filter: SectionFilter::CommentMention {
                extra_patterns: Vec::new(),
                include_own: false,
            },
            sort: SortKey::default(),
            repos_updated_within_days: None,
            exclude: Vec::new(),
        },
        Section {
            title: "Review Requests".into(),
            query: Some("is:pr is:open review-requested:@me".into()),
            repos: Vec::new(),
            columns: default_columns(),
            filter: SectionFilter::None,
            sort: SortKey::default(),
            repos_updated_within_days: None,
            exclude: Vec::new(),
        },
    ]
}

fn default_columns() -> Vec<Column> {
    vec![
        Column::State,
        Column::Repo,
        Column::Number,
        Column::Title,
        Column::Author,
        Column::Updated,
    ]
}

fn default_db_path() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            dirs::home_dir()
                .unwrap_or_default()
                .join(".local")
                .join("share")
        })
        .join("ghbox")
        .join("state.db")
}

fn config_path() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join(".config"))
        .join("ghbox")
        .join("config.toml")
}

impl Config {
    pub fn load() -> Result<Self> {
        Self::load_from(&config_path())
    }

    pub fn load_from(path: &Path) -> Result<Self> {
        let config = if path.exists() {
            let text = std::fs::read_to_string(path)?;
            toml::from_str(&text).map_err(|e| Error::Config(format!("{}: {e}", path.display())))?
        } else {
            Self::default()
        };
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<()> {
        if self.sections.is_empty() {
            return Err(Error::Config(
                "sections must not be empty (omit the key entirely for the defaults)".into(),
            ));
        }
        for section in &self.sections {
            if section.query.is_none() && section.repos.is_empty() {
                return Err(Error::Config(format!(
                    "section {:?}: needs `query`, `repos`, or both",
                    section.title
                )));
            }
            if section.repos_updated_within_days.is_some() && section.repos.is_empty() {
                return Err(Error::Config(format!(
                    "section {:?}: repos_updated_within_days only applies to `repos` sources",
                    section.title
                )));
            }
            if section
                .repos_updated_within_days
                .is_some_and(|d| d > MAX_REPOS_WINDOW_DAYS)
            {
                return Err(Error::Config(format!(
                    "section {:?}: repos_updated_within_days must be <= {MAX_REPOS_WINDOW_DAYS}",
                    section.title
                )));
            }
            for repo in &section.repos {
                if !is_valid_repo(repo) {
                    return Err(Error::Config(format!(
                        "section {:?}: invalid repo {repo:?} (expected \"owner/name\")",
                        section.title
                    )));
                }
            }
            if let SectionFilter::CommentMention { extra_patterns, .. } = &section.filter {
                for pattern in extra_patterns {
                    regex::Regex::new(pattern).map_err(|e| {
                        Error::Config(format!(
                            "section {:?}: invalid extra pattern {pattern:?}: {e}",
                            section.title
                        ))
                    })?;
                }
            }
        }
        let kb = &self.keybindings;
        let bindings = [
            ("up", &kb.up),
            ("down", &kb.down),
            ("next_section", &kb.next_section),
            ("prev_section", &kb.prev_section),
            ("open", &kb.open),
            ("done", &kb.done),
            ("refresh", &kb.refresh),
            ("quit", &kb.quit),
        ];
        for (i, (name_a, binding_a)) in bindings.iter().enumerate() {
            for (name_b, binding_b) in &bindings[i + 1..] {
                for key in &binding_a.0 {
                    if binding_b.0.contains(key) {
                        return Err(Error::Config(format!(
                            "keybindings: {name_a} and {name_b} are both bound to \"{key}\""
                        )));
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(toml_text: &str) -> Result<Config> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, toml_text).unwrap();
        Config::load_from(&path)
    }

    #[test]
    fn missing_file_yields_default_two_sections() {
        let cfg = Config::load_from(Path::new("/nonexistent/config.toml")).unwrap();
        assert_eq!(cfg.poll_interval_secs, 300);
        assert!(cfg.db_path.ends_with("ghbox/state.db"));
        assert_eq!(cfg.sections.len(), 2);
        assert_eq!(cfg.sections[0].title, "Merge Requests");
        assert!(matches!(
            cfg.sections[0].filter,
            SectionFilter::CommentMention { .. }
        ));
        assert_eq!(cfg.sections[1].filter, SectionFilter::None);
    }

    #[test]
    fn sections_key_omitted_uses_defaults() {
        let cfg = parse("poll_interval_secs = 60\n").unwrap();
        assert_eq!(cfg.poll_interval_secs, 60);
        assert_eq!(cfg.sections.len(), 2);
    }

    #[test]
    fn explicit_empty_sections_is_error() {
        assert!(parse("sections = []\n").is_err());
    }

    #[test]
    fn full_section_parses() {
        let cfg = parse(
            r#"
[[sections]]
title = "マージ依頼"
query = "is:pr is:open mentions:@me"
columns = ["repo", "number", "title", "author", "comment"]
filter = { type = "comment-mention", extra_patterns = ["(?i)ship\\s*it"] }

[[sections]]
title = "自分が関わるPR"
query = "is:pr is:open involves:@me"
filter = { type = "command", command = "jq -r .id" }
"#,
        )
        .unwrap();
        assert_eq!(cfg.sections.len(), 2);
        assert_eq!(cfg.sections[0].columns[4], Column::Comment);
        assert_eq!(
            cfg.sections[0].filter,
            SectionFilter::CommentMention {
                extra_patterns: vec!["(?i)ship\\s*it".into()],
                include_own: false,
            }
        );
        assert_eq!(
            cfg.sections[1].filter,
            SectionFilter::Command {
                command: "jq -r .id".into()
            }
        );
        // columns omitted → defaults
        assert_eq!(cfg.sections[1].columns, default_columns());
    }

    #[test]
    fn default_sections_all_include_updated_column() {
        for section in default_sections() {
            assert!(
                section.columns.contains(&Column::Updated),
                "section {:?} lacks the updated column",
                section.title
            );
        }
    }

    #[test]
    fn sort_omitted_defaults_to_updated() {
        let cfg = parse("[[sections]]\ntitle = \"t\"\nquery = \"q\"\n").unwrap();
        assert_eq!(cfg.sections[0].sort, SortKey::Updated);
    }

    #[test]
    fn sort_created_parses() {
        let cfg =
            parse("[[sections]]\ntitle = \"t\"\nquery = \"q\"\nsort = \"created\"\n").unwrap();
        assert_eq!(cfg.sections[0].sort, SortKey::Created);
    }

    #[test]
    fn unknown_sort_is_error() {
        assert!(parse("[[sections]]\ntitle = \"t\"\nquery = \"q\"\nsort = \"bogus\"\n").is_err());
    }

    #[test]
    fn filter_omitted_is_none() {
        let cfg = parse("[[sections]]\ntitle = \"t\"\nquery = \"q\"\n").unwrap();
        assert_eq!(cfg.sections[0].filter, SectionFilter::None);
    }

    #[test]
    fn unknown_column_is_error() {
        let err = parse("[[sections]]\ntitle = \"t\"\nquery = \"q\"\ncolumns = [\"bogus\"]\n");
        assert!(err.is_err());
    }

    #[test]
    fn unknown_filter_type_is_error() {
        let err =
            parse("[[sections]]\ntitle = \"t\"\nquery = \"q\"\nfilter = { type = \"bogus\" }\n");
        assert!(err.is_err());
    }

    #[test]
    fn misplaced_filter_key_is_error() {
        // command key on a comment-mention filter must be rejected
        let err = parse(
            "[[sections]]\ntitle = \"t\"\nquery = \"q\"\nfilter = { type = \"comment-mention\", command = \"x\" }\n",
        );
        assert!(err.is_err());
    }

    #[test]
    fn include_own_parses() {
        let cfg = parse(
            "[[sections]]\ntitle = \"t\"\nquery = \"q\"\nfilter = { type = \"comment-mention\", include_own = true }\n",
        )
        .unwrap();
        assert_eq!(
            cfg.sections[0].filter,
            SectionFilter::CommentMention {
                extra_patterns: vec![],
                include_own: true,
            }
        );
    }

    #[test]
    fn include_own_omitted_defaults_to_false() {
        let cfg = parse(
            "[[sections]]\ntitle = \"t\"\nquery = \"q\"\nfilter = { type = \"comment-mention\" }\n",
        )
        .unwrap();
        assert_eq!(
            cfg.sections[0].filter,
            SectionFilter::CommentMention {
                extra_patterns: vec![],
                include_own: false,
            }
        );
    }

    #[test]
    fn include_own_on_other_filter_types_is_error() {
        assert!(
            parse(
                "[[sections]]\ntitle = \"t\"\nquery = \"q\"\nfilter = { type = \"none\", include_own = true }\n"
            )
            .is_err()
        );
        assert!(
            parse(
                "[[sections]]\ntitle = \"t\"\nquery = \"q\"\nfilter = { type = \"command\", command = \"x\", include_own = true }\n"
            )
            .is_err()
        );
    }

    #[test]
    fn command_filter_requires_command() {
        let err =
            parse("[[sections]]\ntitle = \"t\"\nquery = \"q\"\nfilter = { type = \"command\" }\n");
        assert!(err.is_err());
    }

    #[test]
    fn invalid_extra_pattern_is_error() {
        let err = parse(
            "[[sections]]\ntitle = \"t\"\nquery = \"q\"\nfilter = { type = \"comment-mention\", extra_patterns = [\"(\"] }\n",
        );
        assert!(err.is_err());
    }

    #[test]
    fn removed_top_level_extra_patterns_is_error() {
        // the pre-rewrite top-level key must now be a typo error
        assert!(parse("extra_patterns = [\"ship it\"]\n").is_err());
    }

    #[test]
    fn unknown_key_is_error() {
        assert!(parse("typo_key = 1\n").is_err());
    }

    #[test]
    fn theme_defaults_and_partial_override() {
        let cfg = parse("[theme]\ntab_active = \"red\"\n").unwrap();
        assert_eq!(cfg.theme.tab_active, ThemeColor::Named(NamedColor::Red));
        // omitted keys keep defaults
        assert_eq!(cfg.theme.selection_bg, ThemeColor::Rgb(0x31, 0x32, 0x44));
    }

    #[test]
    fn hex_color_parses() {
        let cfg = parse("[theme]\nborder = \"#1a2B3c\"\n").unwrap();
        assert_eq!(cfg.theme.border, ThemeColor::Rgb(0x1a, 0x2b, 0x3c));
    }

    #[test]
    fn invalid_color_is_error() {
        assert!(parse("[theme]\nborder = \"mauve\"\n").is_err());
        assert!(parse("[theme]\nborder = \"#12345\"\n").is_err());
    }

    #[test]
    fn keybindings_defaults_and_partial_override() {
        let cfg = parse("[keybindings]\nquit = \"x\"\n").unwrap();
        assert_eq!(cfg.keybindings.quit, KeyBinding(vec![KeySpec::Char('x')]));
        assert_eq!(
            cfg.keybindings.next_section,
            KeyBinding(vec![KeySpec::Right, KeySpec::Char('l')])
        );
    }

    #[test]
    fn special_key_names_parse() {
        let cfg = parse("[keybindings]\nquit = \"esc\"\nopen = \"o\"\n").unwrap();
        assert_eq!(cfg.keybindings.quit, KeyBinding(vec![KeySpec::Esc]));
        assert_eq!(cfg.keybindings.open, KeyBinding(vec![KeySpec::Char('o')]));
    }

    #[test]
    fn keybinding_accepts_string_and_array() {
        let cfg = parse("[keybindings]\ndown = [\"down\", \"j\"]\nopen = \"o\"\n").unwrap();
        assert_eq!(
            cfg.keybindings.down,
            KeyBinding(vec![KeySpec::Down, KeySpec::Char('j')])
        );
        assert_eq!(cfg.keybindings.open, KeyBinding(vec![KeySpec::Char('o')]));
    }

    #[test]
    fn keybinding_empty_array_is_error() {
        assert!(parse("[keybindings]\nquit = []\n").is_err());
    }

    #[test]
    fn keybinding_defaults_are_arrow_first_with_vim() {
        let cfg = parse("").unwrap();
        assert_eq!(
            cfg.keybindings.next_section,
            KeyBinding(vec![KeySpec::Right, KeySpec::Char('l')])
        );
        assert_eq!(
            cfg.keybindings.prev_section,
            KeyBinding(vec![KeySpec::Left, KeySpec::Char('h')])
        );
        assert_eq!(
            cfg.keybindings.down,
            KeyBinding(vec![KeySpec::Down, KeySpec::Char('j')])
        );
        assert_eq!(cfg.keybindings.open, KeyBinding(vec![KeySpec::Char('o')]));
    }

    #[test]
    fn invalid_key_name_is_error() {
        assert!(parse("[keybindings]\nquit = \"ctrl-q\"\n").is_err());
    }

    #[test]
    fn duplicate_keybinding_is_error() {
        let err = parse("[keybindings]\nquit = \"j\"\n").unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("down") && msg.contains("quit"), "got: {msg}");
    }

    #[test]
    fn key_spec_display_roundtrip() {
        assert_eq!(KeySpec::Char('k').to_string(), "k");
        assert_eq!(KeySpec::BackTab.to_string(), "backtab");
    }

    #[test]
    fn left_right_keys_parse() {
        let cfg =
            parse("[keybindings]\nnext_section = \"right\"\nprev_section = \"left\"\n").unwrap();
        assert_eq!(
            cfg.keybindings.next_section,
            KeyBinding(vec![KeySpec::Right])
        );
        assert_eq!(
            cfg.keybindings.prev_section,
            KeyBinding(vec![KeySpec::Left])
        );
        assert_eq!(KeySpec::Left.to_string(), "left");
        assert_eq!(KeySpec::Right.to_string(), "right");
    }

    #[test]
    fn keybinding_primary_returns_first_key() {
        let cfg = parse("[keybindings]\ndown = [\"down\", \"j\"]\n").unwrap();
        assert_eq!(cfg.keybindings.down.primary(), KeySpec::Down);
    }

    #[test]
    fn theme_column_colors_default_and_override() {
        let cfg = parse("").unwrap();
        assert_eq!(cfg.theme.pr_number, ThemeColor::Rgb(0x89, 0xb4, 0xfa));
        assert_eq!(cfg.theme.author, ThemeColor::Rgb(0xf5, 0xc2, 0xe7));
        assert_eq!(cfg.theme.time, ThemeColor::Rgb(0x7f, 0x84, 0x9c));
        let cfg = parse("[theme]\npr_number = \"cyan\"\n").unwrap();
        assert_eq!(cfg.theme.pr_number, ThemeColor::Named(NamedColor::Cyan));
    }

    #[test]
    fn theme_defaults_are_catppuccin_rgb() {
        let cfg = parse("").unwrap();
        assert_eq!(cfg.theme.tab_active, ThemeColor::Rgb(0xcb, 0xa6, 0xf7));
        assert_eq!(cfg.theme.selection_bg, ThemeColor::Rgb(0x31, 0x32, 0x44));
        assert_eq!(cfg.theme.faint, ThemeColor::Rgb(0x6c, 0x70, 0x86));
        assert_eq!(cfg.theme.state_open, ThemeColor::Rgb(0xa6, 0xe3, 0xa1));
        assert_eq!(cfg.theme.state_merged, ThemeColor::Rgb(0xcb, 0xa6, 0xf7));
    }

    #[test]
    fn theme_new_keys_override() {
        let cfg = parse("[theme]\nfaint = \"gray\"\nstate_open = \"#00ff00\"\n").unwrap();
        assert_eq!(cfg.theme.faint, ThemeColor::Named(NamedColor::Gray));
        assert_eq!(cfg.theme.state_open, ThemeColor::Rgb(0x00, 0xff, 0x00));
    }

    #[test]
    fn default_sections_lead_with_state_column_and_icons_on() {
        let cfg = Config::load_from(Path::new("/nonexistent/config.toml")).unwrap();
        assert!(cfg.icons);
        assert_eq!(cfg.sections[0].columns[0], Column::State);
        assert_eq!(cfg.sections[1].columns[0], Column::State);
    }

    #[test]
    fn icons_flag_parses() {
        let cfg = parse("icons = false\n").unwrap();
        assert!(!cfg.icons);
    }

    #[test]
    fn state_column_parses() {
        let cfg =
            parse("[[sections]]\ntitle = \"t\"\nquery = \"q\"\ncolumns = [\"state\", \"title\"]\n")
                .unwrap();
        assert_eq!(cfg.sections[0].columns[0], Column::State);
    }

    #[test]
    fn exclude_is_per_section_and_defaults_to_empty() {
        let cfg = parse(
            "[[sections]]\ntitle = \"a\"\nquery = \"q\"\nexclude = [\"drafts\"]\n\n\
             [[sections]]\ntitle = \"b\"\nquery = \"q\"\n",
        )
        .unwrap();
        assert_eq!(cfg.sections[0].exclude, vec![Exclude::Drafts]);
        assert!(cfg.sections[1].exclude.is_empty());
    }

    #[test]
    fn unknown_exclude_value_is_error() {
        assert!(
            parse("[[sections]]\ntitle = \"t\"\nquery = \"q\"\nexclude = [\"draft\"]\n").is_err()
        );
    }

    #[test]
    fn repos_only_section_parses() {
        let cfg = parse("[[sections]]\ntitle = \"t\"\nrepos = [\"o/r\", \"o2/r2\"]\n").unwrap();
        assert_eq!(cfg.sections[0].query, None);
        assert_eq!(
            cfg.sections[0].repos,
            vec!["o/r".to_string(), "o2/r2".to_string()]
        );
    }

    #[test]
    fn query_and_repos_together_parse() {
        let cfg =
            parse("[[sections]]\ntitle = \"t\"\nquery = \"is:pr\"\nrepos = [\"o/r\"]\n").unwrap();
        assert_eq!(cfg.sections[0].query.as_deref(), Some("is:pr"));
        assert_eq!(cfg.sections[0].repos, vec!["o/r".to_string()]);
    }

    #[test]
    fn section_without_query_or_repos_is_error() {
        let err = parse("[[sections]]\ntitle = \"t\"\n").unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("query") && msg.contains("repos"), "got: {msg}");
    }

    #[test]
    fn empty_repos_without_query_is_error() {
        assert!(parse("[[sections]]\ntitle = \"t\"\nrepos = []\n").is_err());
    }

    #[test]
    fn invalid_repo_format_is_error() {
        for bad in ["owner", "owner/", "/name", "a/b/c", "a b/c", "a\"b/c"] {
            let toml = format!("[[sections]]\ntitle = \"t\"\nrepos = [{bad:?}]\n");
            assert!(parse(&toml).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn review_requested_filter_parses() {
        let cfg = parse(
            "[[sections]]\ntitle = \"t\"\nrepos = [\"o/r\"]\nfilter = { type = \"review-requested\" }\n",
        )
        .unwrap();
        assert_eq!(cfg.sections[0].filter, SectionFilter::ReviewRequested);
    }

    #[test]
    fn review_requested_filter_rejects_other_keys() {
        for extra in [
            "extra_patterns = [\"x\"]",
            "include_own = true",
            "command = \"x\"",
        ] {
            let toml = format!(
                "[[sections]]\ntitle = \"t\"\nquery = \"q\"\nfilter = {{ type = \"review-requested\", {extra} }}\n"
            );
            assert!(parse(&toml).is_err(), "{extra} should be rejected");
        }
    }

    #[test]
    fn repos_window_defaults_to_30_days() {
        let cfg = parse("[[sections]]\ntitle = \"t\"\nrepos = [\"o/r\"]\n").unwrap();
        assert_eq!(cfg.sections[0].repos_updated_within_days, None);
        assert_eq!(cfg.sections[0].repos_window_days(), Some(30));
    }

    #[test]
    fn repos_window_explicit_value() {
        let cfg = parse(
            "[[sections]]\ntitle = \"t\"\nrepos = [\"o/r\"]\nrepos_updated_within_days = 7\n",
        )
        .unwrap();
        assert_eq!(cfg.sections[0].repos_window_days(), Some(7));
    }

    #[test]
    fn repos_window_zero_means_unlimited() {
        let cfg = parse(
            "[[sections]]\ntitle = \"t\"\nrepos = [\"o/r\"]\nrepos_updated_within_days = 0\n",
        )
        .unwrap();
        assert_eq!(cfg.sections[0].repos_window_days(), None);
    }

    #[test]
    fn repos_window_without_repos_is_config_error() {
        let err = parse(
            "[[sections]]\ntitle = \"t\"\nquery = \"is:pr\"\nrepos_updated_within_days = 30\n",
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("repos_updated_within_days"),
            "got: {err}"
        );
    }

    #[test]
    fn repos_window_above_max_is_config_error() {
        let err = parse(
            "[[sections]]\ntitle = \"t\"\nrepos = [\"o/r\"]\nrepos_updated_within_days = 36501\n",
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("repos_updated_within_days"),
            "got: {err}"
        );
    }

    #[test]
    fn repos_window_at_max_is_accepted() {
        let cfg = parse(
            "[[sections]]\ntitle = \"t\"\nrepos = [\"o/r\"]\nrepos_updated_within_days = 36500\n",
        )
        .unwrap();
        assert_eq!(cfg.sections[0].repos_window_days(), Some(36500));
    }
}
