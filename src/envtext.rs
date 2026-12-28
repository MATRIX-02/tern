//! Finds variables in text people paste or open: env files, shell commands, YAML and JSON.
//! Tolerant on purpose. A copied fragment often starts mid-line, so its indentation isn't valid YAML.
use crate::env::{self, upsert};
use crate::vault::Var;
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;

/// Keys that hold variables. When a text has one, everything outside it is something else, such as a manifest's metadata.
const SECTIONS: [&str; 8] = ["env", "environment", "data", "stringData", "variables", "env_variables", "env_vars", "values"];

/// The variables, written as an env file would hold them, and the 1-based numbers of lines that couldn't be read.
pub fn read(text: &str) -> (Vec<Var>, Vec<usize>) {
    let plain = env::parse(text);
    if plain.1.is_empty() {
        return plain;
    }
    let text = text.trim_start_matches('\u{feff}');
    let found = json(text).unwrap_or_else(|| lines(text));
    (found.vars, found.skipped)
}

#[derive(Default)]
struct Found {
    vars: Vec<Var>,
    skipped: Vec<usize>,
}

impl Found {
    /// `value` is what the program should see. `None` when it couldn't be decoded.
    fn add(&mut self, key: &str, value: Option<String>, line: usize) {
        let named = key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') && key.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c));
        match value.filter(|_| named) {
            Some(v) => upsert(&mut self.vars, Var { key: key.into(), value: quote(&v) }),
            None => self.skipped.push(line),
        }
    }

    /// A value already written the way env files write them.
    fn add_written(&mut self, v: Var) {
        let value = if v.value.starts_with(['"', '\'', '`']) { v.value } else { quote(&v.value) };
        upsert(&mut self.vars, Var { key: v.key, value });
    }
}

/// Quote a value only where an env file would otherwise misread it.
fn quote(v: &str) -> String {
    if !v.contains(['\n', '#']) && v.trim() == v && !v.starts_with(['"', '\'', '`']) {
        v.into()
    } else if !v.contains('\'') {
        format!("'{v}'")
    } else {
        format!("\"{}\"", v.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

/// Kubernetes stores a Secret's `data` in base64.
fn base64(s: &str) -> Option<String> {
    let (mut out, mut acc, mut bits) = (vec![], 0u32, 0);
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let n = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".iter().position(|x| *x == c)?;
        acc = (acc << 6 | n as u32) & 0xffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    String::from_utf8(out).ok()
}

// ── JSON ─────────────────────────────────────────────────────────────────────

/// `None` when the text isn't JSON or holds no variables.
fn json(text: &str) -> Option<Found> {
    let t = text.trim().trim_end_matches(',');
    // Lines copied from inside an object or a list are JSON once they're wrapped again.
    let v: Value = [t.to_string(), format!("{{{t}}}"), format!("[{t}]")].iter().find_map(|s| serde_json::from_str(s).ok())?;
    let mut parts = vec![];
    sections(&v, &mut parts);
    if parts.is_empty() {
        parts.push((&v, false));
    }
    let mut found = Found::default();
    for (part, secret) in parts {
        take(part, secret, text, &mut found);
    }
    (!found.vars.is_empty()).then_some(found)
}

/// Every env section, and whether its values are in base64.
fn sections<'a>(v: &'a Value, out: &mut Vec<(&'a Value, bool)>) {
    match v {
        Value::Array(a) => a.iter().for_each(|x| sections(x, out)),
        Value::Object(m) => {
            let secret = m.get("kind").and_then(Value::as_str) == Some("Secret");
            for (k, x) in m {
                if (x.is_object() || x.is_array()) && SECTIONS.iter().any(|s| s.eq_ignore_ascii_case(k)) {
                    out.push((x, secret && k == "data"));
                } else {
                    sections(x, out);
                }
            }
        }
        _ => {}
    }
}

fn take(v: &Value, secret: bool, text: &str, found: &mut Found) {
    let line = |name: &str| text.lines().position(|l| l.contains(&format!("\"{name}\""))).map_or(1, |n| n + 1);
    let written = |v: &Value| match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        v => v.to_string(),
    };
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                let x = written(x);
                found.add(k, if secret { base64(&x) } else { Some(x) }, line(k));
            }
        }
        Value::Array(a) => {
            for x in a {
                let field = |n: &str| x.as_object().and_then(|m| m.iter().find(|(k, _)| k.eq_ignore_ascii_case(n))).map(|(_, v)| v);
                if let Some((k, v)) = x.as_str().and_then(|s| s.split_once('=')) {
                    found.add(k, Some(v.into()), line(k));
                } else if let Some(name) = field("name").and_then(Value::as_str) {
                    found.add(name, field("value").map(written), line(name));
                }
            }
        }
        _ => {}
    }
}

// ── YAML and shell lines ─────────────────────────────────────────────────────

struct Line<'a> {
    /// Where the text starts, after any list dash.
    indent: usize,
    /// Where the line itself starts.
    start: usize,
    dash: bool,
    text: &'a str,
}

impl<'a> Line<'a> {
    fn of(raw: &'a str) -> Self {
        let full = raw.trim();
        let start = raw.len() - raw.trim_start().len();
        let dash = full == "-" || full.starts_with("- ");
        let text = if dash { full[1..].trim_start() } else { full };
        Line { indent: start + full.len() - text.len(), start, dash, text }
    }

    fn blank(&self) -> bool {
        (self.text.is_empty() && !self.dash) || self.text.starts_with('#')
    }

    /// `key: rest`. The colon needs a space after it, so URLs don't count.
    fn key(&self) -> Option<(&'a str, &'a str)> {
        static RE: OnceLock<Regex> = OnceLock::new();
        let re = RE.get_or_init(|| Regex::new(r#"^(?:"([^"]+)"|'([^']+)'|([^\s:"'#\[\]{},][^\s:]*))\s*:(?:\s+(.*))?$"#).unwrap());
        let c = re.captures(self.text)?;
        let key = c.get(1).or(c.get(2)).or(c.get(3))?.as_str();
        Some((key, c.get(4).map_or("", |m| m.as_str())))
    }
}

/// The next line from `i` on that says something.
fn next<'a>(all: &[&'a str], i: usize) -> Option<(usize, Line<'a>)> {
    all.iter().enumerate().skip(i).map(|(n, l)| (n, Line::of(l))).find(|(_, l)| !l.blank())
}

/// The first line inside the key at `i`, when it holds more keys or a list rather than a value.
fn child<'a>(all: &[&'a str], i: usize) -> Option<Line<'a>> {
    let l = Line::of(all[i]);
    let (_, rest) = l.key()?;
    let (_, c) = next(all, i + 1).filter(|_| rest.is_empty() || rest.starts_with('#'))?;
    ((c.start > l.indent && (c.dash || c.key().is_some())) || (c.dash && c.start == l.indent)).then_some(c)
}

fn lines(text: &str) -> Found {
    let all: Vec<&str> = text.lines().collect();
    let section = |i: usize| Line::of(all[i]).key().filter(|(k, _)| SECTIONS.contains(k)).and_then(|(k, _)| Some((k, child(&all, i)?)));
    let sectioned = (0..all.len()).any(|i| section(i).is_some());
    // The first line of the section being read, and whether its values are in base64.
    let mut scope: Option<(Line, bool)> = None;
    let mut found = Found::default();
    let mut i = 0;
    while i < all.len() {
        let l = Line::of(all[i]);
        let no = i + 1;
        if l.blank() || l.text == "---" || l.text == "..." {
            i += 1;
            continue;
        }
        if let Some((k, c)) = section(i) {
            scope = Some((c, k == "data" && in_secret(&all, i)));
            i += 1;
            continue;
        }
        scope = scope.filter(|(c, _)| l.start > c.start || (l.start == c.start && l.dash == c.dash));
        if sectioned && scope.is_none() {
            i += 1;
            continue;
        }
        if let Some(v) = if l.dash { None } else { env::entry(&all, &mut i) } {
            found.add_written(v);
            continue;
        }
        if let Some(v) = assignment(&l) {
            found.add_written(v);
            i += 1;
            continue;
        }
        let Some((key, _)) = l.key() else {
            found.skipped.push(no);
            i += 1;
            continue;
        };
        // Kubernetes lists variables as a `name` with a `value` under it.
        if key == "name" {
            let mut j = i;
            let name = scalar(&all, &mut j);
            if let Some((n, v)) = next(&all, j).filter(|(_, v)| !v.dash) {
                match v.key() {
                    Some(("value", _)) => {
                        i = n;
                        let value = scalar(&all, &mut i);
                        found.add(&name, Some(value), no);
                        continue;
                    }
                    // The value is in a Secret or ConfigMap this text doesn't have.
                    Some(("valueFrom", _)) => {
                        found.skipped.push(no);
                        i = n + 1;
                        while i < all.len() && (Line::of(all[i]).blank() || Line::of(all[i]).start > v.indent) {
                            i += 1;
                        }
                        continue;
                    }
                    _ => {}
                }
            }
        }
        // A lowercase key with others inside it is structure. An uppercase one is a variable without a value,
        // on a first line that lost its indentation.
        if key.contains(|c: char| c.is_ascii_lowercase()) && child(&all, i).is_some() {
            i += 1;
            continue;
        }
        let value = scalar(&all, &mut i);
        let secret = scope.as_ref().is_some_and(|(_, s)| *s);
        found.add(key, if secret { base64(&value) } else { Some(value) }, no);
    }
    found
}

/// Whether the YAML document around line `i` is a Kubernetes Secret.
fn in_secret(all: &[&str], i: usize) -> bool {
    let cut = |l: &&str| l.trim_end() == "---";
    let from = all[..i].iter().rposition(|l| cut(&l)).map_or(0, |n| n + 1);
    let to = all[i..].iter().position(|l| cut(&l)).map_or(all.len(), |n| i + n);
    all[from..to].iter().any(|l| Line::of(l).key().is_some_and(|(k, v)| k == "kind" && v.trim_matches(['"', '\'']) == "Secret"))
}

/// `- KEY=value` from Docker Compose, `$env:KEY = "value"`, `set KEY=value` and a Dockerfile's `ENV KEY=value`.
fn assignment(l: &Line) -> Option<Var> {
    let t = if l.dash {
        l.text
    } else {
        ["$env:", "set ", "env "].iter().find_map(|p| l.text.get(..p.len()).filter(|s| s.eq_ignore_ascii_case(p)).map(|_| l.text[p.len()..].trim()))?
    };
    // Both `- "KEY=value"` and `set "KEY=value"` quote the whole thing.
    let t = ['"', '\''].iter().find_map(|q| t.strip_prefix(*q)?.strip_suffix(*q)).unwrap_or(t);
    env::entry(&[t], &mut 0)
}

/// The value of the key at line `i`, which moves past it.
fn scalar(all: &[&str], i: &mut usize) -> String {
    let l = Line::of(all[*i]);
    let rest = l.key().map_or("", |(_, r)| r);
    *i += 1;
    let mark = rest.split_whitespace().next().unwrap_or("");
    if mark.starts_with(['|', '>']) && mark[1..].chars().all(|c| "+-".contains(c) || c.is_ascii_digit()) {
        return block(all, i, l.indent, mark.starts_with('>'));
    }
    if let Some(q) = rest.chars().next().filter(|c| "\"'".contains(*c)) {
        let (mut s, mut n) = (rest[1..].to_string(), *i);
        loop {
            if let Some(end) = closing(&s, q) {
                *i = n;
                s.truncate(end);
                return if q == '\'' { s.replace("''", "'") } else { serde_json::from_str(&format!("\"{s}\"")).unwrap_or(s) };
            }
            let Some(more) = all.get(n) else { break };
            s.push(' ');
            s.push_str(more.trim());
            n += 1;
        }
        return rest.into(); // never closed, so the quote is part of it
    }
    let bare = |s: &str| if s.starts_with('#') { String::new() } else { s.split(" #").next().unwrap_or("").trim_end().to_string() };
    let mut s = bare(rest);
    // Long values are sometimes wrapped onto deeper lines.
    while let Some(n) = all.get(*i).map(|r| Line::of(r)).filter(|n| !n.blank() && !n.dash && n.start > l.indent && n.key().is_none()) {
        if !s.is_empty() {
            s.push(' ');
        }
        s.push_str(&bare(n.text));
        *i += 1;
    }
    if s == "~" || s == "null" { String::new() } else { s }
}

/// Where a quoted YAML string ends.
fn closing(s: &str, q: char) -> Option<usize> {
    let mut it = s.char_indices().peekable();
    while let Some((n, c)) = it.next() {
        if c == '\\' && q == '"' {
            it.next();
        } else if c == q {
            if q == '\'' && it.peek().is_some_and(|(_, c)| *c == q) {
                it.next();
            } else {
                return Some(n);
            }
        }
    }
    None
}

/// The lines under `|` or `>`. Newlines at the end are dropped: in a variable they're nearly always an accident.
fn block(all: &[&str], i: &mut usize, parent: usize, folded: bool) -> String {
    let start = |l: &str| l.len() - l.trim_start().len();
    let Some(depth) = all[*i..].iter().find(|l| !l.trim().is_empty()).map(|l| start(l)).filter(|d| *d > parent) else { return String::new() };
    let mut s = String::new();
    while let Some(l) = all.get(*i).filter(|l| l.trim().is_empty() || start(l) >= depth) {
        let l = l.get(depth..).unwrap_or("").trim_end();
        if folded && !l.is_empty() && !s.is_empty() && !s.ends_with('\n') {
            s.push(' ');
        }
        s.push_str(l);
        if !folded || l.is_empty() {
            s.push('\n');
        }
        *i += 1;
    }
    s.trim_end().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads `text`, checks the result can be saved as it is, and returns it as `KEY=value` lines.
    fn get(text: &str) -> (String, Vec<usize>) {
        let (vars, skipped) = read(text);
        assert!(env::clean(&vars).unwrap() == vars);
        assert!(read(&text.replace('\n', "\r\n")).0 == vars);
        (env::body(&vars), skipped)
    }

    fn all(text: &str) -> String {
        let (body, skipped) = get(text);
        assert_eq!(skipped, [0usize; 0], "{body}");
        body
    }

    #[test]
    fn env_files_are_kept_as_written() {
        assert_eq!(all("export A=\"x # y\"\nB=http://h/#c"), "A=\"x # y\"\nB=http://h/#c\n");
        assert_eq!(get("A=1\nstray\nP=\"x\ny\""), ("A=1\nP=\"x\ny\"\n".into(), vec![2]));
        assert_eq!(get("nothing here"), (String::new(), vec![1]));
    }

    #[test]
    fn yaml_map_whose_first_line_lost_its_indent() {
        let text = r#"ROOT: "/auth"
  ORIGINS: '["https://a.example.org"]'
  PORT: "6379"
  SSL: "False"
  URL: https://x.example.org/a?b=c
  EMPTY: ""
  NOTE: plain # comment
  HASH: "a#b"
  QUOTE: 'it''s'
  LAST: "tab\tend""#;
        assert_eq!(
            all(text),
            "ROOT=/auth\nORIGINS=[\"https://a.example.org\"]\nPORT=6379\nSSL=False\nURL=https://x.example.org/a?b=c\nEMPTY=\nNOTE=plain\nHASH='a#b'\nQUOTE=it's\nLAST=tab\tend\n"
        );
        assert_eq!(all("A:\n  B: x"), "A=\nB=x\n");
    }

    #[test]
    fn kubernetes_name_value_list() {
        let text = r#" - name: KEY
              value: abc123=
            - name: ID
              value: >-
                1987-x.apps.example.com
            - name: PORT
              value: '10000'
            - name: MONGO
              value: >-
                mongodb+srv://user:pass@db.example.net/
            - name: ORIGINS
              value: >-
                ["https://a.example.org:80","https://b.example.org"]
            - name: FROM_SECRET
              valueFrom:
                secretKeyRef:
                  name: app
                  key: token
            - name: LAST
              value: /auth"#;
        let want = "KEY=abc123=\nID=1987-x.apps.example.com\nPORT=10000\nMONGO=mongodb+srv://user:pass@db.example.net/\nORIGINS=[\"https://a.example.org:80\",\"https://b.example.org\"]\nLAST=/auth\n";
        assert_eq!(get(text), (want.into(), vec![14]));
        assert_eq!(all("name: A\nvalue: 1\n- name: B\n  value: 2"), "A=1\nB=2\n");
    }

    #[test]
    fn whole_manifests_give_only_their_variables() {
        let deploy = "apiVersion: apps/v1\nkind: Deployment\nmetadata:\n  name: web\nspec:\n  containers:\n  - name: app\n    env:\n    - name: A\n      value: x\n    - name: B\n      value: \"2\"\n    image: web:1\n    ports:\n    - name: http\n      containerPort: 80\n";
        assert_eq!(all(deploy), "A=x\nB=2\n");
        let maps = "apiVersion: v1\ndata:\n  A: x\n  PEM: |\n    one\n    two\nkind: ConfigMap\nmetadata:\n  name: c\n---\napiVersion: v1\ndata:\n  S: aMOpIHdvcmxk\n  BAD: \"*\"\nkind: Secret\nstringData:\n  T: aGk=\n";
        assert_eq!(get(maps), ("A=x\nPEM='one\ntwo'\nS=hé world\nT=aGk=\n".into(), vec![14]));
    }

    #[test]
    fn docker_compose() {
        let text = "services:\n  web:\n    image: x\n    environment:\n      - A=1\n      - \"B=two words\"\n      - C=a#b\n    ports:\n      - \"80:80\"\n  db:\n    environment:\n      D: ${D:-x}\n      E:\n    volumes:\n      - a:/b\n";
        assert_eq!(all(text), "A=1\nB=two words\nC='a#b'\nD=${D:-x}\nE=\n");
    }

    #[test]
    fn json_objects_lists_and_fragments() {
        assert_eq!(all("{\n  \"B\": \"x\",\n  \"A\": 1,\n  \"C\": [\"y\"],\n  \"D\": null\n}"), "B=x\nA=1\nC=[\"y\"]\nD=\n");
        assert_eq!(all("  \"A\": \"x\",\n  \"B\": true,\n"), "A=x\nB=true\n");
        assert_eq!(all("[{\"name\": \"A\", \"value\": \"x\", \"slotSetting\": false}]"), "A=x\n");
        assert_eq!(all("{\"name\": \"A\", \"value\": \"x\"},\n{\"name\": \"B\", \"value\": \"y\"},"), "A=x\nB=y\n");
        assert_eq!(all("[{\"Id\": \"1\", \"Config\": {\"Env\": [\"A=x=y\"], \"Image\": \"z\"}}]"), "A=x=y\n");
        assert_eq!(all("{\"kind\": \"Secret\", \"data\": {\"A\": \"aGk=\"}}"), "A=hi\n");
        assert_eq!(get("{\n\"A\": 1,\n\"b c\": 2\n}"), ("A=1\n".into(), vec![3]));
    }

    #[test]
    fn shell_commands() {
        assert_eq!(all("$env:A = \"x y\"\n$env:B='z'\nset C=1\nset \"D=2 3\"\nENV E=4\nexport F=5"), "A=\"x y\"\nB='z'\nC=1\nD=2 3\nE=4\nF=5\n");
    }

    #[test]
    fn odd_text_never_panics() {
        for t in ["-", "- ", ":", "a:", "A: \"", "A: '", "A: |", "A: >-\n\n", "$env:", "é: ü\n  - ñ", "env:\n-", "- name: A\n  value:", "- name: A\n  valueFrom:", "[", "{}", "\"", "A: |\n    x\n  é"] {
            read(t);
        }
        assert_eq!(all("- name: A\n  value:\n- name: B\n  value: 'x\"y'"), "A=\nB=x\"y\n");
        assert_eq!(quote("a'b\"#\\"), r##""a'b\"#\\""##);
    }
}
