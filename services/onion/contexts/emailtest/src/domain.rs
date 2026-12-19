use std::collections::HashMap;

use serde_json::Value;

const BASE_TEMPLATE: &str = include_str!("../templates/base.html");

pub const TEMPLATES: &[&str] = &[
    "auth/email_verification",
    "auth/password_reset",
    "billing/invoice",
    "notifications/notifications",
    "team/access_request",
    "team/invitation",
    "welcome/welcome",
];

pub fn available() -> &'static [&'static str] {
    TEMPLATES
}

pub fn exists(template: &str) -> bool {
    !template.is_empty() && !template.contains("..") && TEMPLATES.contains(&template)
}

fn body_source(template: &str) -> Option<&'static str> {
    match template {
        "auth/email_verification" => {
            Some(include_str!("../templates/auth/email_verification.html"))
        }
        "auth/password_reset" => Some(include_str!("../templates/auth/password_reset.html")),
        "billing/invoice" => Some(include_str!("../templates/billing/invoice.html")),
        "notifications/notifications" => Some(include_str!(
            "../templates/notifications/notifications.html"
        )),
        "team/access_request" => Some(include_str!("../templates/team/access_request.html")),
        "team/invitation" => Some(include_str!("../templates/team/invitation.html")),
        "welcome/welcome" => Some(include_str!("../templates/welcome/welcome.html")),
        _ => None,
    }
}

pub fn render(template: &str, data: &Value) -> Result<String, String> {
    let body = body_source(template).ok_or_else(|| format!("unknown template {template:?}"))?;
    let mut definitions = HashMap::new();
    let base_nodes = parse_template(BASE_TEMPLATE, &mut definitions)?;
    parse_template(body, &mut definitions)?;
    let mut renderer = Renderer {
        definitions,
        output: String::new(),
        stack: vec![ContextItem {
            value: data.clone(),
        }],
    };
    renderer.render_nodes(&base_nodes)?;
    Ok(renderer.output)
}

#[derive(Debug, Clone)]
enum Node {
    Text(String),
    Expr(Expr),
    If {
        condition: Expr,
        then_nodes: Vec<Node>,
        else_nodes: Vec<Node>,
    },
    Range {
        value: Expr,
        nodes: Vec<Node>,
    },
    Call {
        name: String,
        argument: Expr,
    },
}

#[derive(Debug, Clone)]
enum Expr {
    Current,
    Field(String),
    Literal(Value),
    Call(String, Vec<Expr>),
}

#[derive(Debug, Clone)]
enum ExprToken {
    LParen,
    RParen,
    String(String),
    Atom(String),
}

fn parse_template(
    source: &str,
    definitions: &mut HashMap<String, Vec<Node>>,
) -> Result<Vec<Node>, String> {
    let mut tokens = Vec::new();
    let mut rest = source;
    while let Some(start) = rest.find("{{") {
        if start > 0 {
            tokens.push(TemplateToken::Text(rest[..start].to_string()));
        }
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            return Err("unterminated template action".into());
        };
        tokens.push(TemplateToken::Action(after[..end].trim().to_string()));
        rest = &after[end + 2..];
    }
    if !rest.is_empty() {
        tokens.push(TemplateToken::Text(rest.to_string()));
    }
    let mut index = 0;
    let (nodes, terminator) = parse_nodes(&tokens, &mut index, definitions)?;
    if terminator.is_some() {
        return Err("unexpected template terminator".into());
    }
    Ok(nodes)
}

enum TemplateToken {
    Text(String),
    Action(String),
}

enum Terminator {
    Else,
    End,
}

fn parse_nodes(
    tokens: &[TemplateToken],
    index: &mut usize,
    definitions: &mut HashMap<String, Vec<Node>>,
) -> Result<(Vec<Node>, Option<Terminator>), String> {
    let mut nodes = Vec::new();
    while *index < tokens.len() {
        match &tokens[*index] {
            TemplateToken::Text(text) => {
                nodes.push(Node::Text(text.clone()));
                *index += 1;
            }
            TemplateToken::Action(action) => {
                let action = action.trim();
                if action == "else" {
                    *index += 1;
                    return Ok((nodes, Some(Terminator::Else)));
                }
                if action == "end" {
                    *index += 1;
                    return Ok((nodes, Some(Terminator::End)));
                }
                if let Some(rest) = action.strip_prefix("define ") {
                    let name = parse_quoted_name(rest.trim())?;
                    *index += 1;
                    let (body, terminator) = parse_nodes(tokens, index, definitions)?;
                    if !matches!(terminator, Some(Terminator::End)) {
                        return Err(format!("template definition {name:?} is not closed"));
                    }
                    definitions.insert(name, body);
                    continue;
                }
                if let Some(rest) = action.strip_prefix("if ") {
                    *index += 1;
                    let condition = parse_expr_text(rest)?;
                    let (then_nodes, terminator) = parse_nodes(tokens, index, definitions)?;
                    let else_nodes = if matches!(terminator, Some(Terminator::Else)) {
                        let (else_nodes, terminator) = parse_nodes(tokens, index, definitions)?;
                        if !matches!(terminator, Some(Terminator::End)) {
                            return Err("if block is not closed".into());
                        }
                        else_nodes
                    } else {
                        if !matches!(terminator, Some(Terminator::End)) {
                            return Err("if block is not closed".into());
                        }
                        Vec::new()
                    };
                    nodes.push(Node::If {
                        condition,
                        then_nodes,
                        else_nodes,
                    });
                    continue;
                }
                if let Some(rest) = action.strip_prefix("range ") {
                    *index += 1;
                    let value = parse_expr_text(rest)?;
                    let (range_nodes, terminator) = parse_nodes(tokens, index, definitions)?;
                    if !matches!(terminator, Some(Terminator::End)) {
                        return Err("range block is not closed".into());
                    }
                    nodes.push(Node::Range {
                        value,
                        nodes: range_nodes,
                    });
                    continue;
                }
                if let Some(rest) = action.strip_prefix("template ") {
                    *index += 1;
                    let parts = split_expr_tokens(rest)?;
                    let Some(ExprToken::String(name)) = parts.first() else {
                        return Err("template call needs a name".into());
                    };
                    let argument = if parts.len() > 1 {
                        parse_expr_tokens(&parts[1..])?
                    } else {
                        Expr::Current
                    };
                    nodes.push(Node::Call {
                        name: name.clone(),
                        argument,
                    });
                    continue;
                }
                nodes.push(Node::Expr(parse_expr_text(action)?));
                *index += 1;
            }
        }
    }
    Ok((nodes, None))
}

fn parse_quoted_name(raw: &str) -> Result<String, String> {
    let tokens = split_expr_tokens(raw)?;
    match tokens.first() {
        Some(ExprToken::String(name)) => Ok(name.clone()),
        _ => Err("expected quoted template name".into()),
    }
}

fn parse_expr_text(raw: &str) -> Result<Expr, String> {
    let tokens = split_expr_tokens(raw)?;
    parse_expr_tokens(&tokens)
}

fn split_expr_tokens(raw: &str) -> Result<Vec<ExprToken>, String> {
    let bytes = raw.as_bytes();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_whitespace() {
            index += 1;
            continue;
        }
        if byte == b'(' {
            tokens.push(ExprToken::LParen);
            index += 1;
            continue;
        }
        if byte == b')' {
            tokens.push(ExprToken::RParen);
            index += 1;
            continue;
        }
        if byte == b'"' {
            index += 1;
            let mut value = String::new();
            let mut closed = false;
            while index < bytes.len() {
                let c = bytes[index] as char;
                if c == '\\' && index + 1 < bytes.len() {
                    index += 1;
                    let escaped = bytes[index] as char;
                    value.push(match escaped {
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        '\\' => '\\',
                        '"' => '"',
                        other => other,
                    });
                    index += 1;
                    continue;
                }
                if c == '"' {
                    index += 1;
                    closed = true;
                    break;
                }
                let ch = raw[index..].chars().next().unwrap_or_default();
                value.push(ch);
                index += ch.len_utf8();
            }
            if !closed {
                return Err("unterminated string in template expression".into());
            }
            tokens.push(ExprToken::String(value));
            continue;
        }
        let start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'('
            && bytes[index] != b')'
            && bytes[index] != b'"'
        {
            index += 1;
        }
        tokens.push(ExprToken::Atom(raw[start..index].to_string()));
    }
    Ok(tokens)
}

fn parse_expr_tokens(tokens: &[ExprToken]) -> Result<Expr, String> {
    let mut index = 0;
    let expr = parse_expr_at(tokens, &mut index)?;
    if index != tokens.len() {
        return Err("unexpected token in template expression".into());
    }
    Ok(expr)
}

fn parse_expr_at(tokens: &[ExprToken], index: &mut usize) -> Result<Expr, String> {
    if *index >= tokens.len() {
        return Err("missing template expression".into());
    }
    match &tokens[*index] {
        ExprToken::LParen => {
            *index += 1;
            let expr = parse_expr_at(tokens, index)?;
            if !matches!(tokens.get(*index), Some(ExprToken::RParen)) {
                return Err("missing closing parenthesis in template expression".into());
            }
            *index += 1;
            Ok(expr)
        }
        ExprToken::String(value) => {
            *index += 1;
            Ok(Expr::Literal(Value::String(value.clone())))
        }
        ExprToken::Atom(atom) => {
            *index += 1;
            if atom == "." {
                return Ok(Expr::Current);
            }
            if let Some(field) = atom.strip_prefix('.') {
                return Ok(Expr::Field(field.to_string()));
            }
            let mut args = Vec::new();
            while *index < tokens.len() && !matches!(tokens[*index], ExprToken::RParen) {
                args.push(parse_expr_at(tokens, index)?);
            }
            Ok(Expr::Call(atom.clone(), args))
        }
        ExprToken::RParen => Err("unexpected closing parenthesis in template expression".into()),
    }
}

struct ContextItem {
    value: Value,
}

struct Renderer {
    definitions: HashMap<String, Vec<Node>>,
    output: String,
    stack: Vec<ContextItem>,
}

impl Renderer {
    fn current(&self) -> &Value {
        &self.stack.last().expect("template context").value
    }

    fn eval(&self, expr: &Expr) -> Value {
        match expr {
            Expr::Current => self.current().clone(),
            Expr::Field(field) => self.current().get(field).cloned().unwrap_or(Value::Null),
            Expr::Literal(value) => value.clone(),
            Expr::Call(name, args) => self.call(name, args),
        }
    }

    fn call(&self, name: &str, args: &[Expr]) -> Value {
        match name {
            "langOf" => Value::String("en".into()),
            "dirOf" => Value::String("ltr".into()),
            "alignOf" => Value::String("left".into()),
            "appURL" => {
                let name = args
                    .first()
                    .map(|arg| value_string(&self.eval(arg)))
                    .unwrap_or_default();
                let url = match name.as_str() {
                    "auth" => onion_platform::config::AUTH_APP_URL,
                    "hub" => onion_platform::config::HUB_APP_URL,
                    "erp" => onion_platform::config::ERP_APP_URL,
                    "hr" => onion_platform::config::HR_APP_URL,
                    "crm" => onion_platform::config::CRM_APP_URL,
                    "finance" => onion_platform::config::FINANCE_APP_URL,
                    "flow" => onion_platform::config::FLOW_APP_URL,
                    "insights" => onion_platform::config::INSIGHTS_APP_URL,
                    _ => onion_platform::config::LANDING_URL,
                };
                Value::String(url.to_string())
            }
            "action" => {
                let url = args
                    .first()
                    .map(|arg| self.eval(arg))
                    .unwrap_or(Value::Null);
                let label = args.get(1).map(|arg| self.eval(arg)).unwrap_or(Value::Null);
                let mut object = serde_json::Map::new();
                object.insert("URL".into(), url);
                object.insert("Label".into(), label);
                Value::Object(object)
            }
            "eq" => {
                let left = args
                    .first()
                    .map(|arg| self.eval(arg))
                    .unwrap_or(Value::Null);
                let right = args.get(1).map(|arg| self.eval(arg)).unwrap_or(Value::Null);
                Value::Bool(left == right)
            }
            _ => Value::Null,
        }
    }

    fn truthy(value: &Value) -> bool {
        match value {
            Value::Null => false,
            Value::Bool(value) => *value,
            Value::Number(number) => number.as_f64().unwrap_or(0.0) != 0.0,
            Value::String(text) => !text.is_empty(),
            Value::Array(items) => !items.is_empty(),
            Value::Object(object) => !object.is_empty(),
        }
    }

    fn render_nodes(&mut self, nodes: &[Node]) -> Result<(), String> {
        for node in nodes {
            match node {
                Node::Text(text) => self.output.push_str(text),
                Node::Expr(expr) => {
                    let value = self.eval(expr);
                    let url_context = self.output.ends_with("href=\"")
                        || self.output.ends_with("src=\"")
                        || self.output.ends_with("action=\"");
                    let rendered = if url_context {
                        url_escape(&value_string(&value))
                    } else {
                        onion_platform::email::escape(&value_string(&value))
                    };
                    self.output.push_str(&rendered);
                }
                Node::If {
                    condition,
                    then_nodes,
                    else_nodes,
                } => {
                    if Self::truthy(&self.eval(condition)) {
                        self.render_nodes(then_nodes)?;
                    } else {
                        self.render_nodes(else_nodes)?;
                    }
                }
                Node::Range { value, nodes } => {
                    let value = self.eval(value);
                    if let Value::Array(items) = value {
                        for item in items {
                            self.stack.push(ContextItem { value: item });
                            self.render_nodes(nodes)?;
                            self.stack.pop();
                        }
                    }
                }
                Node::Call { name, argument } => {
                    let argument = self.eval(argument);
                    let definition = self
                        .definitions
                        .get(name)
                        .cloned()
                        .ok_or_else(|| format!("unknown template {name:?}"))?;
                    self.stack.push(ContextItem { value: argument });
                    let result = self.render_nodes(&definition);
                    self.stack.pop();
                    result?;
                }
            }
        }
        Ok(())
    }
}

fn value_string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(value) => value.to_string(),
        Value::Number(number) => number.to_string(),
        Value::Array(_) | Value::Object(_) => serde_json::to_string(value).unwrap_or_default(),
    }
}

fn url_escape(raw: &str) -> String {
    let trimmed = raw.trim();
    let lower = trimmed.to_lowercase();
    let has_scheme = trimmed.find(':').is_some_and(|index| {
        index > 0
            && trimmed[..index]
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
            && trimmed[..index]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
    });
    let safe_scheme = !has_scheme
        || lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
        || trimmed.starts_with("//")
        || trimmed.starts_with('/');
    if !safe_scheme {
        return "#ZgotmplZ".into();
    }
    let mut normalized = String::with_capacity(raw.len());
    for character in raw.chars() {
        match character {
            ' ' => normalized.push_str("%20"),
            '"' => normalized.push_str("%22"),
            '<' => normalized.push_str("%3C"),
            '>' => normalized.push_str("%3E"),
            '`' => normalized.push_str("%60"),
            '\n' | '\r' | '\t' => {}
            other => normalized.push(other),
        }
    }
    onion_platform::email::escape(&normalized)
}

pub fn html_to_text(markup: &str) -> String {
    use std::sync::OnceLock;
    static RAW: OnceLock<regex::Regex> = OnceLock::new();
    static TAGS: OnceLock<regex::Regex> = OnceLock::new();
    let raw = RAW.get_or_init(|| {
        regex::Regex::new(r"(?is)<(?:style|script)\b[^>]*>.*?(?:</(?:style|script)\s*>|$)")
            .expect("raw regex")
    });
    let tags = TAGS.get_or_init(|| regex::Regex::new("<[^>]+>").expect("tag regex"));
    let without_raw = raw.replace_all(markup, " ");
    let without_tags = tags.replace_all(&without_raw, " ");
    html_unescape(without_tags.trim())
}

fn html_unescape(value: &str) -> String {
    value
        .replace("&#34;", "\"")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", "\u{a0}")
        .replace("&middot;", "·")
        .replace("&mdash;", "—")
        .replace("&ndash;", "–")
        .replace("&hellip;", "…")
        .replace("&amp;", "&")
}
