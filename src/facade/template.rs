//! Rendering of README content and license files from facade configuration.

use std::fmt::Write as _;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::facade::config::{
    Config, CustomLicense, DocEntry, LicenseHolder, LicenseSelection, UpstreamConfig,
    UpstreamRelationship,
};

/// Apache 2.0 license text with a copyright placeholder.
const APACHE2_TEMPLATE: &str = r#"                                 Apache License
                           Version 2.0, January 2004
                        http://www.apache.org/licenses/

   TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

   1. Definitions.

      "License" shall mean the terms and conditions for use, reproduction,
      and distribution as defined by Sections 1 through 9 of this document.

      "Licensor" shall mean the copyright owner or entity authorized by
      the copyright owner that is granting the License.

      "Legal Entity" shall mean the union of the acting entity and all
      other entities that control, are controlled by, or are under common
      control with that entity. For the purposes of this definition,
      "control" means (i) the power, direct or indirect, to cause the
      direction or management of such entity, whether by contract or
      otherwise, or (ii) ownership of fifty percent (50%) or more of the
      outstanding shares, or (iii) beneficial ownership of such entity.

      "You" (or "Your") shall mean an individual or Legal Entity
      exercising permissions granted by this License.

      "Source" form shall mean the preferred form for making modifications,
      including but not limited to software source code, documentation
      source, and configuration files.

      "Object" form shall mean any form resulting from mechanical
      transformation or translation of a Source form, including but
      not limited to compiled object code, generated documentation,
      and conversions to other media types.

      "Work" shall mean the work of authorship, whether in Source or
      Object form, made available under the License, as indicated by a
      copyright notice that is included in or attached to the work
      (an example is provided in the Appendix below).

      "Derivative Works" shall mean any work, whether in Source or Object
      form, that is based on (or derived from) the Work and for which the
      editorial revisions, annotations, elaborations, or other modifications
      represent, as a whole, an original work of authorship. For the purposes
      of this License, Derivative Works shall not include works that remain
      separable from, or merely link (or bind by name) to the interfaces of,
      the Work and Derivative Works thereof.

      "Contribution" shall mean any work of authorship, including
      the original version of the Work and any modifications or additions
      to that Work or Derivative Works thereof, that is intentionally
      submitted to Licensor for inclusion in the Work by the copyright owner
      or by an individual or Legal Entity authorized to submit on behalf of
      the copyright owner. For the purposes of this definition, "submitted"
      means any form of electronic, verbal, or written communication sent
      to the Licensor or its representatives, including but not limited to
      communication on electronic mailing lists, source code control systems,
      and issue tracking systems that are managed by, or on behalf of, the
      Licensor for the purpose of discussing and improving the Work, but
      excluding communication that is conspicuously marked or otherwise
      designated in writing by the copyright owner as "Not a Contribution."

      "Contributor" shall mean Licensor and any individual or Legal Entity
      on behalf of whom a Contribution has been received by Licensor and
      subsequently incorporated within the Work.

   2. Grant of Copyright License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      copyright license to reproduce, prepare Derivative Works of,
      publicly display, publicly perform, sublicense, and distribute the
      Work and such Derivative Works in Source or Object form.

   3. Grant of Patent License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      (except as stated in this section) patent license to make, have made,
      use, offer to sell, sell, import, and otherwise transfer the Work,
      where such license applies only to those patent claims licensable
      by such Contributor that are necessarily infringed by their
      Contribution(s) alone or by combination of their Contribution(s)
      with the Work to which such Contribution(s) was submitted. If You
      institute patent litigation against any entity (including a
      cross-claim or counterclaim in a lawsuit) alleging that the Work
      or a Contribution incorporated within the Work constitutes direct
      or contributory patent infringement, then any patent licenses
      granted to You under this License for that Work shall terminate
      as of the date such litigation is filed.

   4. Redistribution. You may reproduce and distribute copies of the
      Work or Derivative Works thereof in any medium, with or without
      modifications, and in Source or Object form, provided that You
      meet the following conditions:

      (a) You must give any other recipients of the Work or
          Derivative Works a copy of this License; and

      (b) You must cause any modified files to carry prominent notices
          stating that You changed the files; and

      (c) You must retain, in the Source form of any Derivative Works
          that You distribute, all copyright, patent, trademark, and
          attribution notices from the Source form of the Work,
          excluding those notices that do not pertain to any part of
          the Derivative Works; and

      (d) If the Work includes a "NOTICE" text file as part of its
          distribution, then any Derivative Works that You distribute must
          include a readable copy of the attribution notices contained
          within such NOTICE file, excluding those notices that do not
          pertain to any part of the Derivative Works, in at least one
          of the following places: within a NOTICE text file distributed
          as part of the Derivative Works; within the Source form or
          documentation, if provided along with the Derivative Works; or,
          within a display generated by the Derivative Works, if and
          wherever such third-party notices normally appear. The contents
          of the NOTICE file are for informational purposes only and
          do not modify the License. You may add Your own attribution
          notices within Derivative Works that You distribute, alongside
          or as an addendum to the NOTICE text from the Work, provided
          that such additional attribution notices cannot be construed
          as modifying the License.

      You may add Your own copyright statement to Your modifications and
      may provide additional or different license terms and conditions
      for use, reproduction, or distribution of Your modifications, or
      for any such Derivative Works as a whole, provided Your use,
      reproduction, and distribution of the Work otherwise complies with
      the conditions stated in this License.

   5. Submission of Contributions. Unless You explicitly state otherwise,
      any Contribution intentionally submitted for inclusion in the Work
      by You to the Licensor shall be under the terms and conditions of
      this License, without any additional terms or conditions.
      Notwithstanding the above, nothing herein shall supersede or modify
      the terms of any separate license agreement you may have executed
      with Licensor regarding such Contributions.

   6. Trademarks. This License does not grant permission to use the trade
      names, trademarks, service marks, or product names of the Licensor,
      except as required for reasonable and customary use in describing the
      origin of the Work and reproducing the content of the NOTICE file.

   7. Disclaimer of Warranty. Unless required by applicable law or
      agreed to in writing, Licensor provides the Work (and each
      Contributor provides its Contributions) on an "AS IS" BASIS,
      WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or
      implied, including, without limitation, any warranties or conditions
      of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A
      PARTICULAR PURPOSE. You are solely responsible for determining the
      appropriateness of using or redistributing the Work and assume any
      risks associated with Your exercise of permissions under this License.

   8. Limitation of Liability. In no event and under no legal theory,
      whether in tort (including negligence), contract, or otherwise,
      unless required by applicable law (such as deliberate and grossly
      negligent acts) or agreed to in writing, shall any Contributor be
      liable to You for damages, including any direct, indirect, special,
      incidental, or consequential damages of any character arising as a
      result of this License or out of the use or inability to use the
      Work (including but not limited to damages for loss of goodwill,
      work stoppage, computer failure or malfunction, or any and all
      other commercial damages or losses), even if such Contributor
      has been advised of the possibility of such damages.

   9. Accepting Warranty or Additional Liability. While redistributing
      the Work or Derivative Works thereof, You may choose to offer,
      and charge a fee for, acceptance of support, warranty, indemnity,
      or other liability obligations and/or rights consistent with this
      License. However, in accepting such obligations, You may act only
      on Your own behalf and on Your sole responsibility, not on behalf
      of any other Contributor, and only if You agree to indemnify,
      defend, and hold each Contributor harmless for any liability
      incurred by, or claims asserted against, such Contributor by reason
      of your accepting any such warranty or additional liability.

   END OF TERMS AND CONDITIONS

   APPENDIX: How to apply the Apache License to your work.

      To apply the Apache License to your work, attach the following
      boilerplate notice, with the fields enclosed by brackets "[]"
      replaced with your own identifying information. (Don't include
      the brackets!)  The text should be enclosed in the appropriate
      comment syntax for the file format. We also recommend that a
      file or class name and description of purpose be included on the
      same "printed page" as the copyright notice for easier
      identification within third-party archives.

   {{COPYRIGHT}}

   Licensed under the Apache License, Version 2.0 (the "License");
   you may not use this file except in compliance with the License.
   You may obtain a copy of the License at

       http://www.apache.org/licenses/LICENSE-2.0

   Unless required by applicable law or agreed to in writing, software
   distributed under the License is distributed on an "AS IS" BASIS,
   WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
   See the License for the specific language governing permissions and
   limitations under the License.
"#;

/// MIT license text with a copyright placeholder.
const MIT_TEMPLATE: &str = r#"MIT License

{{COPYRIGHT}}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
"#;

/// Returns the current UTC year, falling back to the Unix epoch on clock errors.
#[must_use]
pub fn current_utc_year() -> i32 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    utc_year_from_unix_secs(secs)
}

/// Converts seconds since the Unix epoch to a UTC calendar year.
#[must_use]
pub fn utc_year_from_unix_secs(secs: u64) -> i32 {
    let days_u64 = secs.checked_div(86_400).unwrap_or(0);
    let days = i64::try_from(days_u64).unwrap_or(0);
    // Howard Hinnant's civil-from-days algorithm (days since 1970-01-01).
    let z = days.saturating_add(719_468);
    let era = if z >= 0 { z } else { z.saturating_sub(146_096) }
        .checked_div(146_097)
        .unwrap_or(0);
    let doe = z.saturating_sub(era.saturating_mul(146_097));
    let yoe = doe
        .saturating_sub(doe.checked_div(1_460).unwrap_or(0))
        .saturating_add(doe.checked_div(36_524).unwrap_or(0))
        .saturating_sub(doe.checked_div(146_096).unwrap_or(0))
        .checked_div(365)
        .unwrap_or(0);
    let mut y = yoe.saturating_add(era.saturating_mul(400));
    let doy = doe.saturating_sub(
        365_i64
            .saturating_mul(yoe)
            .saturating_add(yoe.checked_div(4).unwrap_or(0))
            .saturating_sub(yoe.checked_div(100).unwrap_or(0)),
    );
    let mp = 5_i64
        .saturating_mul(doy)
        .saturating_add(2)
        .checked_div(153)
        .unwrap_or(0);
    let m = if mp < 10 {
        mp.saturating_add(3)
    } else {
        mp.saturating_sub(9)
    };
    if m <= 2 {
        y = y.saturating_add(1);
    }
    i32::try_from(y).unwrap_or(1970)
}

/// Renders the complete README for a facade configuration.
#[must_use]
pub fn build_readme(cfg: &Config) -> String {
    let mut out = String::new();

    out.push_str("<div align=\"center\">\n\n");
    let _ = writeln!(out, "# {}\n", cfg.name);
    let _ = writeln!(out, "**{}**\n", cfg.tagline);
    out.push_str(&build_badges(cfg).join("\n"));
    out.push_str("\n\n</div>\n\n---\n\n");

    out.push_str("## Quick Start\n\n");
    out.push_str(cfg.quick_start.trim());
    out.push_str("\n\n");

    out.push_str("## Highlights\n\n");
    for item in &cfg.highlights {
        let _ = writeln!(out, "- {item}");
    }
    out.push('\n');
    for section in &cfg.sections {
        let _ = writeln!(out, "## {}\n", section.title.trim());
        out.push_str(section.content.trim());
        out.push_str("\n\n");
    }

    write_documentation(&mut out, cfg);
    if let Some(upstream) = &cfg.upstream {
        write_upstream(&mut out, upstream);
    }

    out.push_str("## License\n\n");
    write_license_section(&mut out, cfg);
    out.push('\n');

    out
}

/// Builds Markdown links for the configured badges.
fn build_badges(cfg: &Config) -> Vec<String> {
    let mut badges = Vec::new();
    if cfg.badges.ci.enabled {
        if cfg.badges.ci.workflow == "ci.yml" {
            badges.push(format!(
                "[![CI](https://badgers.space/github/checks/{}/{}?corner_radius=0&label=build)](https://github.com/{}/actions)",
                cfg.repo, cfg.badges.ci.branch, cfg.repo
            ));
        } else {
            badges.push(format!(
                "[![CI](https://github.com/{}/actions/workflows/{}/badge.svg?branch={})](https://github.com/{}/actions/workflows/{})",
                cfg.repo, cfg.badges.ci.workflow, cfg.badges.ci.branch, cfg.repo, cfg.badges.ci.workflow
            ));
        }
    }
    if cfg.badges.release {
        badges.push(format!(
            "[![Release](https://badgers.space/github/release/{}?corner_radius=0&color=ea7233)](https://github.com/{}/releases)",
            cfg.repo, cfg.repo
        ));
    }
    if cfg.badges.license
        && let LicenseSelection::Custom(custom) = &cfg.license.selection
    {
        let name = custom_license_name(custom);
        let label = markdown_label(name);
        let badge = url_component(name);
        let file = url_component(&custom.file);
        badges.push(format!(
            "[![{label}](https://badgers.space/badge/license/{badge}/007ec6?corner_radius=0)]({file})"
        ));
    }
    if cfg.badges.license
        && let LicenseSelection::BuiltIn(raw_types) = &cfg.license.selection
    {
        let types = builtin_license_types(raw_types);
        if let Some(filename) = builtin_license_filename(cfg, &types) {
            let has_mit = types.contains(&"MIT");
            let has_apache = types.contains(&"APACHE-2.0");
            let badge_license = if has_mit && has_apache {
                Some("MIT%20%7C%20Apache-2.0")
            } else if has_apache {
                Some("Apache-2.0")
            } else if has_mit {
                Some("MIT")
            } else {
                None
            };
            if let Some(badge_license) = badge_license {
                badges.push(format!(
                    "[![License](https://badgers.space/badge/license/{badge_license}/007ec6?corner_radius=0)]({filename})"
                ));
            }
        }
    }
    for custom in &cfg.badges.custom {
        if !custom.image.is_empty() && !custom.url.is_empty() {
            let label = if custom.label.is_empty() {
                "badge"
            } else {
                custom.label.as_str()
            };
            badges.push(format!("[![{label}]({})]({})", custom.image, custom.url));
        }
    }
    badges
}

/// Appends the configured documentation links to a README.
fn write_documentation(out: &mut String, cfg: &Config) {
    let doc_items: [(&Option<DocEntry>, &str, &str); 3] = [
        (
            &cfg.documentation.architecture,
            "Architecture",
            "docs/architecture.md",
        ),
        (
            &cfg.documentation.development,
            "Development",
            "docs/development.md",
        ),
        (
            &cfg.documentation.deployment,
            "Deployment",
            "docs/deployment.md",
        ),
    ];
    if doc_items.iter().all(|(entry, _, _)| entry.is_none()) {
        return;
    }
    out.push_str("## Documentation\n\n");
    for (entry, default_title, default_path) in doc_items {
        let Some(entry) = entry else {
            continue;
        };
        let title = if entry.title.is_empty() {
            default_title
        } else {
            entry.title.as_str()
        };
        let path = if entry.path.is_empty() {
            default_path
        } else {
            entry.path.as_str()
        };
        if entry.description.is_empty() {
            let _ = writeln!(out, "- **[{title}]({path})**");
        } else {
            let _ = writeln!(out, "- **[{title}]({path})**: {}", entry.description);
        }
    }
    out.push('\n');
}

/// Returns the custom license's configured or default display name.
fn custom_license_name(custom: &CustomLicense) -> &str {
    custom.name.as_deref().map_or("Custom license", str::trim)
}

/// Escapes plain text for use as a Markdown link label.
fn markdown_label(name: &str) -> String {
    let mut label = String::with_capacity(name.len());
    for ch in name.chars() {
        if ch.is_ascii_punctuation() {
            label.push('\\');
        }
        label.push(ch);
    }
    label
}

/// Encodes one filename or badge label as a URL path component.
fn url_component(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

/// Appends attribution to the upstream repository.
fn write_upstream(out: &mut String, upstream: &UpstreamConfig) {
    out.push_str("## Upstream\n\nThis project is ");
    out.push_str(match upstream.relationship {
        UpstreamRelationship::BasedOn => "based on ",
        UpstreamRelationship::Port => "a port of ",
        UpstreamRelationship::Fork => "a fork of ",
    });
    out.push('[');
    for ch in upstream.name.trim().chars() {
        if matches!(ch, '[' | ']' | '\\') {
            out.push('\\');
        }
        out.push(ch);
    }
    let _ = write!(out, "](<{}>).\n\n", upstream.url);
}

/// Appends the configured license description to a README.
fn write_license_section(out: &mut String, cfg: &Config) {
    if !cfg.license.text.is_empty() {
        out.push_str(cfg.license.text.trim());
        return;
    }
    let raw_types = match &cfg.license.selection {
        LicenseSelection::Unlicensed => {
            out.push_str("UNLICENSED: internal lab tool.");
            write_license_note(out, cfg);
            return;
        }
        LicenseSelection::Custom(custom) => {
            let label = markdown_label(custom_license_name(custom));
            let file = url_component(&custom.file);
            let _ = write!(out, "[{label}]({file})");
            write_license_note(out, cfg);
            return;
        }
        LicenseSelection::BuiltIn(types) => types,
    };
    let types = builtin_license_types(raw_types);
    let has_mit = types.contains(&"MIT");
    let has_apache = types.contains(&"APACHE-2.0");
    let lic_text = builtin_license_filename(cfg, &types).map_or_else(String::new, |filename| {
        if has_mit && has_apache {
            format!("Dual-licensed under [MIT or Apache-2.0]({filename}), at your option.")
        } else if has_apache {
            format!("[Apache-2.0]({filename})")
        } else if has_mit {
            format!("[MIT]({filename})")
        } else {
            String::new()
        }
    });
    out.push_str(&lic_text);
    write_license_note(out, cfg);
}

/// Deduplicates configured built-in license identifiers while preserving order.
#[must_use]
pub fn builtin_license_types(raw_types: &[String]) -> Vec<&str> {
    let mut unique = Vec::new();
    for raw in raw_types {
        let name = raw.as_str();
        if !unique.contains(&name) {
            unique.push(name);
        }
    }
    unique
}

/// Resolves the output filename for built-in licenses.
#[must_use]
pub fn builtin_license_filename<'a>(cfg: &'a Config, types: &[&str]) -> Option<&'a str> {
    if types.is_empty() {
        return None;
    }
    if !cfg.license.filename.is_empty() {
        return Some(cfg.license.filename.as_str());
    }
    match types {
        ["APACHE-2.0"] => Some("LICENSE-APACHE"),
        ["MIT"] => Some("LICENSE-MIT"),
        [_, ..] => Some("LICENSE"),
        [] => None,
    }
}

/// Renders one or more built-in licenses concatenated into a single document.
#[must_use]
pub fn build_license_combined(cfg: &Config, types: &[&str], year: i32) -> String {
    let mut parts = Vec::new();
    for &license_type in types {
        match license_type {
            "MIT" => parts.push(build_license_mit(cfg, year)),
            "APACHE-2.0" => parts.push(build_license_apache(cfg, year)),
            _ => {}
        }
    }
    parts.join("\n---\n\n")
}

/// Appends an optional notice after the default license description.
fn write_license_note(out: &mut String, cfg: &Config) {
    if !cfg.license.note.is_empty() {
        out.push(' ');
        out.push_str(cfg.license.note.trim());
    }
}

/// Renders the MIT license with the configured copyright holders.
#[must_use]
pub fn build_license_mit(cfg: &Config, year: i32) -> String {
    let copyright = format_holder(cfg.license.holder.as_ref(), year);
    MIT_TEMPLATE.replacen("{{COPYRIGHT}}", &copyright, 1)
}

/// Renders the Apache 2.0 license with the configured copyright holders.
#[must_use]
pub fn build_license_apache(cfg: &Config, year: i32) -> String {
    let copyright = match cfg.license.holder.as_ref() {
        None => format!("Copyright {year} Delnegend"),
        Some(LicenseHolder::Single(name)) if !name.starts_with("Copyright") => {
            format!("Copyright {year} {name}")
        }
        holder => format_holder(holder, year),
    }
    .replace('\n', "\n   ");
    APACHE2_TEMPLATE.replacen("{{COPYRIGHT}}", &copyright, 1)
}

/// Formats copyright statements for the configured holders and year.
fn format_holder(holder: Option<&LicenseHolder>, year: i32) -> String {
    let format_item = |name: &str| {
        if name.starts_with("Copyright") {
            name.to_string()
        } else {
            format!("Copyright (c) {year} {name}")
        }
    };
    match holder {
        None => format_item("Delnegend"),
        Some(LicenseHolder::Single(name)) => format_item(name),
        Some(LicenseHolder::Multiple(items)) => items
            .iter()
            .map(|item| format_item(item))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}
