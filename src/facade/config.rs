//! Configuration types and YAML parsing for generated project facades.

use std::fmt;

use serde::Deserialize;
use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};

/// A custom linked badge displayed in the README.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomBadge {
    /// Alternative text for the badge image.
    #[serde(default)]
    pub label: String,
    /// URL of the badge image.
    pub image: String,
    /// Destination reached when the badge is clicked.
    pub url: String,
}

/// Settings for the GitHub Actions badge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CiBadgeConfig {
    /// Whether to display the CI badge.
    pub enabled: bool,
    /// Workflow filename used for the badge.
    pub workflow: String,
    /// Branch whose workflow status is displayed.
    pub branch: String,
}

impl Default for CiBadgeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            workflow: "ci.yml".to_string(),
            branch: "main".to_string(),
        }
    }
}

impl<'de> Deserialize<'de> for CiBadgeConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        /// Deserializes either a boolean or a workflow settings map.
        struct CiVisitor;

        impl<'de> Visitor<'de> for CiVisitor {
            type Value = CiBadgeConfig;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a boolean or a map with optional 'workflow' and 'branch'")
            }

            fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
                Ok(CiBadgeConfig {
                    enabled: v,
                    workflow: "ci.yml".to_string(),
                    branch: "main".to_string(),
                })
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut workflow = String::new();
                let mut branch = String::new();
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "workflow" => {
                            workflow = map.next_value()?;
                        }
                        "branch" => {
                            branch = map.next_value()?;
                        }
                        other => {
                            return Err(de::Error::unknown_field(other, &["workflow", "branch"]));
                        }
                    }
                }
                if workflow.is_empty() {
                    workflow = "ci.yml".to_string();
                }
                if branch.is_empty() {
                    branch = "main".to_string();
                }
                Ok(CiBadgeConfig {
                    enabled: true,
                    workflow,
                    branch,
                })
            }
        }

        deserializer.deserialize_any(CiVisitor)
    }
}

/// Badge selections and custom badges for the README.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BadgesConfig {
    /// CI badge settings.
    pub ci: CiBadgeConfig,
    /// Whether to show the latest release badge.
    pub release: bool,
    /// Whether to show a license badge.
    pub license: bool,
    /// Additional linked badges.
    pub custom: Vec<CustomBadge>,
}

/// A README documentation link and its optional description.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocEntry {
    /// Link title, or an empty string to use the default.
    pub title: String,
    /// Link path, or an empty string to use the default.
    pub path: String,
    /// Optional description displayed beside the link.
    pub description: String,
}

impl<'de> Deserialize<'de> for DocEntry {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        /// Deserializes a documentation entry from a string or map.
        struct DocEntryVisitor;

        impl<'de> Visitor<'de> for DocEntryVisitor {
            type Value = DocEntry;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a string description or a map with title/path/description")
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(DocEntry {
                    title: String::new(),
                    path: String::new(),
                    description: v.trim().to_string(),
                })
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut entry = DocEntry::default();
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "title" => entry.title = map.next_value()?,
                        "path" => entry.path = map.next_value()?,
                        "description" => entry.description = map.next_value()?,
                        other => {
                            return Err(de::Error::unknown_field(
                                other,
                                &["title", "path", "description"],
                            ));
                        }
                    }
                }
                Ok(entry)
            }
        }

        deserializer.deserialize_any(DocEntryVisitor)
    }
}

/// Documentation links included in the README.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DocumentationConfig {
    /// Architecture documentation link.
    pub architecture: Option<DocEntry>,
    /// Development documentation link.
    pub development: Option<DocEntry>,
    /// Deployment documentation link.
    pub deployment: Option<DocEntry>,
}

/// One or more copyright holders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LicenseHolder {
    /// A single copyright holder.
    Single(String),
    /// Multiple copyright holders.
    Multiple(Vec<String>),
}

impl<'de> Deserialize<'de> for LicenseHolder {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        /// Deserializes a holder from a string or a sequence of strings.
        struct HolderVisitor;

        impl<'de> Visitor<'de> for HolderVisitor {
            type Value = LicenseHolder;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a copyright holder string or list of strings")
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(LicenseHolder::Single(v.to_string()))
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element::<String>()? {
                    items.push(item);
                }
                Ok(LicenseHolder::Multiple(items))
            }
        }

        deserializer.deserialize_any(HolderVisitor)
    }
}

/// License selection as represented in the YAML input.
enum RawLicenseType {
    /// The project is explicitly unlicensed.
    Unlicensed,
    /// The project supplies its own license file.
    Custom,
    /// The selected normalized license identifiers.
    List(Vec<String>),
}

impl<'de> Deserialize<'de> for RawLicenseType {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        /// Deserializes and validates the license type selection.
        struct TypeVisitor;

        impl<'de> Visitor<'de> for TypeVisitor {
            type Value = RawLicenseType;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter
                    .write_str("false, 'custom', or a list containing 'MIT' and/or 'APACHE-2.0'")
            }

            fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if v {
                    Err(de::Error::invalid_value(de::Unexpected::Bool(v), &self))
                } else {
                    Ok(RawLicenseType::Unlicensed)
                }
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if v == "custom" {
                    Ok(RawLicenseType::Custom)
                } else {
                    Err(de::Error::invalid_value(de::Unexpected::Str(v), &self))
                }
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut types = Vec::new();
                while let Some(raw) = seq.next_element::<String>()? {
                    let norm = raw.trim().to_uppercase();
                    if norm != "MIT" && norm != "APACHE-2.0" {
                        return Err(de::Error::custom(format!(
                            "unsupported license '{raw}'; use 'MIT' or 'APACHE-2.0' in the list, or set 'license.type' to 'custom' for a license file"
                        )));
                    }
                    types.push(norm);
                }
                if types.is_empty() {
                    return Err(de::Error::custom(
                        "field 'license.type' list cannot be empty",
                    ));
                }
                Ok(RawLicenseType::List(types))
            }
        }

        deserializer.deserialize_any(TypeVisitor)
    }
}

/// A user-maintained license next to the facade configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomLicense {
    /// The existing license file's basename.
    pub file: String,
    /// Optional README and badge label.
    pub name: Option<String>,
}

/// The available ways to specify a project's license.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LicenseSelection {
    /// No license is provided.
    Unlicensed,
    /// Built-in licenses to generate.
    BuiltIn(Vec<String>),
    /// Existing license to link without generating it.
    Custom(CustomLicense),
}

/// License selection and optional README and copyright overrides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LicenseConfig {
    /// How the project's license is provided.
    pub selection: LicenseSelection,
    /// Optional copyright holder or holders.
    pub holder: Option<LicenseHolder>,
    /// Optional replacement text for the README license section.
    pub text: String,
    /// Optional note appended to the README license section.
    pub note: String,
    /// Optional output filename for built-in licenses.
    pub filename: String,
}

impl<'de> Deserialize<'de> for LicenseConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        /// Deserializes a license configuration map.
        struct LicenseVisitor;

        impl<'de> Visitor<'de> for LicenseVisitor {
            type Value = LicenseConfig;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a license configuration map")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut raw_type: Option<RawLicenseType> = None;
                let mut holder: Option<LicenseHolder> = None;
                let mut text = String::new();
                let mut note = String::new();
                let mut filename = None;
                let mut file = None;
                let mut name = None;

                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "year" => {
                            return Err(de::Error::custom(
                                "field 'license.year' is removed; current year is always used automatically",
                            ));
                        }
                        "type" => raw_type = Some(map.next_value()?),
                        "holder" => holder = Some(map.next_value()?),
                        "text" => text = map.next_value()?,
                        "note" => note = map.next_value()?,
                        "filename" => filename = Some(map.next_value::<String>()?),
                        "file" => file = Some(map.next_value::<String>()?),
                        "name" => name = Some(map.next_value::<String>()?),
                        other => {
                            return Err(de::Error::custom(format!(
                                "unknown field in license: '{other}'"
                            )));
                        }
                    }
                }

                let Some(parsed_type) = raw_type else {
                    return Err(de::Error::custom("missing required field 'license.type'"));
                };

                let selection = match parsed_type {
                    RawLicenseType::Custom => {
                        if filename.is_some() || holder.is_some() {
                            return Err(de::Error::custom(
                                "fields 'license.filename' and 'license.holder' do not apply to a custom license",
                            ));
                        }
                        let file = file.ok_or_else(|| {
                            de::Error::custom(
                                "missing required field 'license.file' for a custom license",
                            )
                        })?;
                        LicenseSelection::Custom(CustomLicense { file, name })
                    }
                    other @ (RawLicenseType::List(_) | RawLicenseType::Unlicensed) => {
                        if file.is_some() || name.is_some() {
                            return Err(de::Error::custom(
                                "fields 'license.file' and 'license.name' require 'license.type: custom'",
                            ));
                        }
                        if let RawLicenseType::List(list) = other {
                            LicenseSelection::BuiltIn(list)
                        } else {
                            LicenseSelection::Unlicensed
                        }
                    }
                };

                Ok(LicenseConfig {
                    selection,
                    holder,
                    text,
                    note,
                    filename: filename.unwrap_or_default(),
                })
            }
        }

        deserializer.deserialize_map(LicenseVisitor)
    }
}

/// A custom README section with a heading and Markdown content.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomSection {
    /// Section heading without Markdown heading markers.
    pub title: String,
    /// Markdown content displayed below the heading.
    pub content: String,
}

/// How the project relates to its upstream repository.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpstreamRelationship {
    /// The project is based on the upstream repository.
    #[default]
    BasedOn,
    /// The project ports the upstream repository.
    Port,
    /// The project forks the upstream repository.
    Fork,
}

/// Attribution for the repository this project is based on.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpstreamConfig {
    /// Display name of the upstream project.
    pub name: String,
    /// HTTP(S) URL of the upstream repository.
    pub url: String,
    /// Relationship described in the README.
    #[serde(default)]
    pub relationship: UpstreamRelationship,
}

/// Complete configuration for generating a project facade.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Optional schema URI from the YAML document.
    #[serde(rename = "$schema", default)]
    pub schema: String,
    /// Project name displayed in the README.
    pub name: String,
    /// GitHub repository identifier used in badge links.
    pub repo: String,
    /// Short project description displayed beneath the title.
    pub tagline: String,
    /// Badge selections.
    pub badges: BadgesConfig,
    /// Quick-start content.
    pub quick_start: String,
    /// Project highlights.
    pub highlights: Vec<String>,
    /// Additional README sections, in display order.
    #[serde(default)]
    pub sections: Vec<CustomSection>,
    /// Documentation links.
    #[serde(default)]
    pub documentation: DocumentationConfig,
    /// Optional upstream attribution.
    #[serde(default)]
    pub upstream: Option<UpstreamConfig>,
    /// License settings.
    pub license: LicenseConfig,
}

impl Config {
    /// Validates required content and optional upstream and license settings.
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("missing required field: 'name'".to_string());
        }
        if self.repo.trim().is_empty() {
            return Err("missing required field: 'repo'".to_string());
        }
        if self.tagline.trim().is_empty() {
            return Err("missing required field: 'tagline'".to_string());
        }
        if self.quick_start.trim().is_empty() {
            return Err("missing required field: 'quick_start'".to_string());
        }
        if self.highlights.is_empty() {
            return Err("field 'highlights' must be a non-empty list of strings".to_string());
        }
        for section in &self.sections {
            if section.title.trim().is_empty() || section.title.contains(['\n', '\r']) {
                return Err(
                    "field 'sections.title' must be a non-empty single-line heading".to_string(),
                );
            }
            if section.content.trim().is_empty() {
                return Err("field 'sections.content' must not be empty".to_string());
            }
        }
        if let Some(upstream) = &self.upstream {
            if upstream.name.trim().is_empty() || upstream.name.contains(['\n', '\r']) {
                return Err(
                    "field 'upstream.name' must be a non-empty single-line name".to_string()
                );
            }
            let url = upstream
                .url
                .strip_prefix("https://")
                .or_else(|| upstream.url.strip_prefix("http://"));
            if !url.is_some_and(|rest| {
                !rest.is_empty()
                    && !rest.starts_with(['/', '?', '#'])
                    && !rest.contains(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '\\'))
            }) {
                return Err("field 'upstream.url' must be an HTTP(S) repository URL".to_string());
            }
        }
        let filename = &self.license.filename;
        if !filename.is_empty()
            && (filename == "."
                || filename == ".."
                || filename.contains(['/', '\\', ':'])
                || ["README.md", "README.yml", "README.yaml"]
                    .iter()
                    .any(|reserved| filename.eq_ignore_ascii_case(reserved)))
        {
            return Err("field 'license.filename' must be a plain filename that does not collide with a README file".to_string());
        }
        if let LicenseSelection::Custom(custom) = &self.license.selection {
            validate_custom_license(custom)?;
        }
        Ok(())
    }

    /// Parses and validates a YAML facade configuration.
    pub fn parse(data: &str) -> Result<Self, String> {
        let cfg: Self =
            serde_saphyr::from_str(data).map_err(|err| format!("YAML validation error: {err}"))?;
        cfg.validate()?;
        Ok(cfg)
    }
}

/// Rejects paths, managed filenames, and labels that cannot render on one line.
fn validate_custom_license(custom: &CustomLicense) -> Result<(), String> {
    let file = custom.file.as_str();
    if file.trim().is_empty()
        || file.trim() != file
        || file.ends_with('.')
        || file.contains(['/', '\\', ':', '<', '>', '"', '|', '?', '*'])
        || file.chars().any(char::is_control)
    {
        return Err(
            "field 'license.file' must be a plain filename beside the configuration".to_string(),
        );
    }
    if file
        .rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("yaml"))
        || [
            "README.md",
            "README.yml",
            "Cargo.toml",
            "clippy.toml",
            "bunfig.toml",
            "docker-compose.yml",
        ]
        .iter()
        .any(|managed| file.eq_ignore_ascii_case(managed))
    {
        return Err("field 'license.file' must not name another Stencil-managed file".to_string());
    }
    if custom.name.as_deref().is_some_and(|name| {
        name.trim().is_empty()
            || name
                .chars()
                .any(|ch| ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}'))
    }) {
        return Err("field 'license.name' must be a non-empty single-line name".to_string());
    }
    Ok(())
}
