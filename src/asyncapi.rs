use crate::domain::models::{BreakKind, CompatBreak, Impact};
use crate::yaml::{Mapping, Value};
use std::collections::{BTreeMap, HashMap};

pub struct AsyncApiSpec {
    pub channel: String,
    pub operation: String, // PUB or SUB
    pub yaml_content: String,
    pub deprecated: bool,
}

/// The one-line description of the single operation in a channel snippet, in
/// the order a Producer is likeliest to have written one: the operation's
/// `summary`, its message's `summary`, the channel's `summary`, then the
/// first sentence of the operation's, the channel's or the message's
/// `description`. Both 2.x (channel-nested operations) and 3.x shapes.
pub fn channel_summary(snippet: &str) -> Option<String> {
    let root: Value = crate::yaml::from_str(snippet).ok()?;
    let first_entry = |key: &str| -> Option<Value> {
        root.get(key)?
            .as_object()?
            .iter()
            .next()
            .map(|(_, v)| v.clone())
    };
    let channel = first_entry("channels");
    let operation = first_entry("operations").or_else(|| {
        let channel = channel.as_ref()?;
        ["publish", "subscribe"]
            .iter()
            .find_map(|op| channel.get(op).cloned())
    });
    let message = operation
        .as_ref()
        .and_then(|op| op.get("message").cloned())
        .or_else(|| {
            channel
                .as_ref()?
                .get("messages")?
                .as_object()?
                .iter()
                .next()
                .map(|(_, v)| v.clone())
        });
    let text = |node: &Option<Value>, key: &str| -> Option<String> {
        node.as_ref()?
            .get(key)?
            .as_str()
            .and_then(crate::descriptions::first_sentence)
    };
    text(&operation, "summary")
        .or_else(|| text(&message, "summary"))
        .or_else(|| text(&channel, "summary"))
        .or_else(|| text(&operation, "description"))
        .or_else(|| text(&channel, "description"))
        .or_else(|| text(&message, "description"))
}

/// The `servers` of a document that name a host, as `(location, address)`:
/// the splitter copies them into every channel's snippet, so each Consumer is
/// pointed at this one broker. 2.x reads `url`, 3.x `host`; an address with
/// `{variables}`, or a 2.x `url` starting with `/` or `.`, is portable and
/// not answered. An unreadable document answers none.
pub fn absolute_server_urls(yaml_str: &str) -> Vec<(String, String)> {
    let Ok(root) = crate::yaml::from_str::<Value>(yaml_str) else {
        return Vec::new();
    };
    let v3 = root
        .get("asyncapi")
        .and_then(Value::as_str)
        .is_some_and(|v| v.starts_with("3."));
    let field = if v3 { "host" } else { "url" };
    let Some(servers) = root.get("servers").and_then(Value::as_object) else {
        return Vec::new();
    };
    servers
        .iter()
        .filter_map(|(name, server)| {
            let address = server.get(field)?.as_str()?;
            let relative = address.is_empty()
                || address.contains('{')
                || (!v3 && (address.starts_with('/') || address.starts_with('.')));
            (!relative).then(|| (format!("servers.{name}.{field}"), address.to_string()))
        })
        .collect()
}

pub fn split_asyncapi(yaml_str: &str) -> Result<Vec<AsyncApiSpec>, String> {
    let root: Value = crate::yaml::from_str(yaml_str)
        .map_err(|e| format!("Failed to parse AsyncAPI YAML: {}", e))?;

    let version = root.get("asyncapi").and_then(|v| v.as_str()).unwrap_or("");
    if version.starts_with("3.") {
        split_asyncapi_v3(&root)
    } else {
        split_asyncapi_v2(&root)
    }
}

fn split_asyncapi_v2(root: &Value) -> Result<Vec<AsyncApiSpec>, String> {
    let mut specs = Vec::new();

    if let Some(channels) = root.get("channels").and_then(|c| c.as_object()) {
        for (channel_name, channel_value) in channels {
            let channel_name_str = channel_name.as_str();

            if let Some(_publish) = channel_value.get("publish") {
                specs.push(create_spec_v2(
                    root,
                    channel_name_str,
                    "PUB",
                    channel_value,
                    "publish",
                )?);
            }
            if let Some(_subscribe) = channel_value.get("subscribe") {
                specs.push(create_spec_v2(
                    root,
                    channel_name_str,
                    "SUB",
                    channel_value,
                    "subscribe",
                )?);
            }
        }
    }

    Ok(specs)
}

fn split_asyncapi_v3(root: &Value) -> Result<Vec<AsyncApiSpec>, String> {
    let mut specs = Vec::new();

    let operations = root
        .get("operations")
        .and_then(|o| o.as_object())
        .ok_or_else(|| "AsyncAPI 3.x document has no 'operations' section".to_string())?;

    let channels = root.get("channels").and_then(|c| c.as_object());

    for (_op_name, op_value) in operations {
        let action = op_value
            .get("action")
            .and_then(|a| a.as_str())
            .ok_or_else(|| "Operation missing 'action' field".to_string())?;

        let operation = match action {
            "send" => "PUB",
            "receive" => "SUB",
            other => return Err(format!("Unknown operation action: {}", other)),
        };

        // Resolve channel reference
        let channel_ref = op_value
            .get("channel")
            .and_then(|c| c.get("$ref"))
            .and_then(|r| r.as_str());
        let channel_name = if let Some(ref_str) = channel_ref {
            // e.g. "#/channels/UserSignup"
            ref_str
                .strip_prefix("#/channels/")
                .ok_or_else(|| format!("Unsupported channel $ref: {}", ref_str))?
        } else {
            // channel might be inline or referenced by key directly
            return Err("Operation missing channel.$ref".to_string());
        };

        // Resolve the channel address (the actual topic/path name) or fall back to the channel key
        let channel_address = channels
            .and_then(|chs| chs.get(channel_name))
            .and_then(|ch| ch.get("address"))
            .and_then(|a| a.as_str())
            .unwrap_or(channel_name);

        specs.push(create_spec_v3(
            root,
            channel_name,
            channel_address,
            operation,
            op_value,
            channels,
        )?);
    }

    Ok(specs)
}

fn create_spec_v3(
    root: &Value,
    channel_key: &str,
    channel_address: &str,
    operation: &str,
    op_value: &Value,
    channels: Option<&Mapping>,
) -> Result<AsyncApiSpec, String> {
    let mut snippet = Mapping::new();

    // Copy top-level fields except channels and operations
    if let Some(m) = root.as_object() {
        for (k, v) in m {
            let key_str = k.as_str();
            if key_str != "channels" && key_str != "operations" {
                snippet.insert(k.clone(), v.clone());
            }
        }
    }

    // Include only the referenced channel
    if let Some(chs) = channels
        && let Some(ch_value) = chs.get(channel_key)
    {
        let mut ch_map = Mapping::new();
        ch_map.insert(channel_key.to_string(), ch_value.clone());
        snippet.insert("channels".to_string(), Value::Object(ch_map));
    }

    // Include only this operation
    let mut ops = Mapping::new();
    // Use a synthetic key based on action + channel
    let op_key = format!("{}_{}", operation.to_lowercase(), channel_key);
    ops.insert(op_key, op_value.clone());
    snippet.insert("operations".to_string(), Value::Object(ops));

    let yaml_content = crate::yaml::to_string(&Value::Object(snippet))
        .map_err(|e| format!("Failed to serialize AsyncAPI snippet: {}", e))?;

    Ok(AsyncApiSpec {
        channel: channel_address.to_string(),
        operation: operation.to_string(),
        yaml_content,
        deprecated: is_marked_deprecated(op_value),
    })
}

fn create_spec_v2(
    root: &Value,
    channel_name: &str,
    operation: &str,
    channel_value: &Value,
    op_key: &str,
) -> Result<AsyncApiSpec, String> {
    let mut snippet = Mapping::new();

    // Copy top-level fields except channels
    if let Some(m) = root.as_object() {
        for (k, v) in m {
            if k != "channels" {
                snippet.insert(k.clone(), v.clone());
            }
        }
    }

    let mut channels = Mapping::new();
    let mut channel_map = channel_value.as_object().cloned().unwrap_or_default();

    // Remove other operations from this channel in the snippet
    let other_op = if op_key == "publish" {
        "subscribe"
    } else {
        "publish"
    };
    channel_map.remove(other_op);

    channels.insert(channel_name.to_string(), Value::Object(channel_map));
    snippet.insert("channels".to_string(), Value::Object(channels));

    let yaml_content = crate::yaml::to_string(&Value::Object(snippet))
        .map_err(|e| format!("Failed to serialize AsyncAPI snippet: {}", e))?;

    let deprecated = channel_value
        .get(op_key)
        .map(is_marked_deprecated)
        .unwrap_or(false);

    Ok(AsyncApiSpec {
        channel: channel_name.to_string(),
        operation: operation.to_string(),
        yaml_content,
        deprecated,
    })
}

/// `deprecated: true` or the common `x-deprecated: true` extension on an
/// operation, message, or schema node.
fn is_marked_deprecated(node: &Value) -> bool {
    ["deprecated", "x-deprecated"]
        .iter()
        .any(|key| node.get(key).and_then(Value::as_bool).unwrap_or(false))
}

/// Check if a new AsyncAPI endpoint snippet is backward-compatible with the old one.
/// Breaking changes:
/// - a message was removed from the channel (unless the old message was marked deprecated)
/// - a message payload or payload property changed type (or `$ref` target)
/// - a payload property was removed (unless the old property was marked deprecated)
///
/// Adding messages, adding properties, and metadata/description changes are OK.
/// Enum value changes and `required` changes are not analyzed.
///
/// Returns Ok(()) if compatible, Err(description) if breaking.
pub fn check_backward_compatibility(old_yaml: &str, new_yaml: &str) -> Result<(), String> {
    match collect_backward_breaks(old_yaml, new_yaml)?
        .into_iter()
        .next()
    {
        Some(first) => Err(first.message),
        None => Ok(()),
    }
}

/// Every breaking change between two documents (san-1061), in the order of
/// the walk; [`check_backward_compatibility`] answers with the first.
pub fn collect_backward_breaks(old_yaml: &str, new_yaml: &str) -> Result<Vec<CompatBreak>, String> {
    let old: Value = crate::yaml::from_str(old_yaml)
        .map_err(|e| format!("Failed to parse old AsyncAPI YAML: {}", e))?;
    let new: Value = crate::yaml::from_str(new_yaml)
        .map_err(|e| format!("Failed to parse new AsyncAPI YAML: {}", e))?;

    let old_messages = collect_messages(&old);
    let new_messages = collect_messages(&new);

    let mut breaks = Vec::new();
    for (name, old_message) in &old_messages {
        match new_messages.get(name) {
            None => {
                if !is_marked_deprecated(old_message) {
                    breaks.push(CompatBreak::new(
                        BreakKind::MessageRemoved,
                        name.as_str(),
                        format!("Message '{}' was removed", name),
                    ));
                }
            }
            Some(new_message) => match (old_message.get("payload"), new_message.get("payload")) {
                (Some(old_payload), Some(new_payload)) => {
                    let mut mismatches = Vec::new();
                    find_schema_mismatches(
                        &format!("{}.payload", name),
                        old_payload,
                        new_payload,
                        &mut mismatches,
                    );
                    breaks.extend(mismatches.into_iter().map(describe_change));
                }
                (Some(_), None) => {
                    breaks.push(CompatBreak::new(
                        BreakKind::PayloadRemoved,
                        format!("{}.payload", name),
                        format!("Payload of message '{}' was removed", name),
                    ));
                }
                _ => {}
            },
        }
    }

    Ok(breaks)
}

/// Collect all messages of a document keyed by a stable name: the message
/// `name`/`title` when present, otherwise a channel/operation-derived key.
fn collect_messages(root: &Value) -> HashMap<String, &Value> {
    let mut messages = HashMap::new();
    let Some(channels) = root.get("channels").and_then(Value::as_object) else {
        return messages;
    };

    for (channel_name, channel_value) in channels {
        let channel_name = channel_name.as_str();

        // AsyncAPI 3.x: channels.<name>.messages.<msgName>
        if let Some(v3_messages) = channel_value.get("messages").and_then(Value::as_object) {
            for (message_name, message) in v3_messages {
                let message_name = message_name.as_str();
                messages.insert(format!("{}/{}", channel_name, message_name), message);
            }
        }

        // AsyncAPI 2.x: channels.<name>.publish|subscribe.message (optionally oneOf)
        for op_key in ["publish", "subscribe"] {
            let Some(message) = channel_value.get(op_key).and_then(|op| op.get("message")) else {
                continue;
            };
            if let Some(one_of) = message.get("oneOf").and_then(Value::as_array) {
                for (index, variant) in one_of.iter().enumerate() {
                    messages.insert(message_key(channel_name, op_key, variant, index), variant);
                }
            } else {
                messages.insert(message_key(channel_name, op_key, message, 0), message);
            }
        }
    }

    messages
}

fn message_key(channel: &str, op_key: &str, message: &Value, index: usize) -> String {
    let name = message
        .get("name")
        .or_else(|| message.get("title"))
        .and_then(Value::as_str);
    match name {
        Some(name) => format!("{}/{}/{}", channel, op_key, name),
        None => format!("{}/{}/#{}", channel, op_key, index),
    }
}

/// A structural incompatibility found by [`find_schema_mismatch`], carried as
/// data so each caller can phrase it for its own direction: `old`/`new` are
/// the walk's first/second schema — a stored-vs-submitted comparison reads
/// them as before/after, an expectation-vs-contract one as consumer/producer.
enum SchemaMismatch {
    RefChanged {
        path: String,
        old: String,
        new: String,
    },
    TypeChanged {
        path: String,
        old: String,
        new: String,
    },
    PropertyMissing {
        path: String,
    },
}

/// Recursively find the first place `new` fails to provide what `old` has:
/// a property present in `old` but absent from `new` (unless `old` marks it
/// deprecated), or a type/`$ref` that differs.
fn find_schema_mismatch(path: &str, old: &Value, new: &Value) -> Result<(), SchemaMismatch> {
    let mut mismatches = Vec::new();
    find_schema_mismatches(path, old, new, &mut mismatches);
    match mismatches.into_iter().next() {
        Some(first) => Err(first),
        None => Ok(()),
    }
}

/// Every place `new` fails to provide what `old` has, in walk order. A
/// changed `$ref` or type is one mismatch: what lies below it is not compared.
fn find_schema_mismatches(path: &str, old: &Value, new: &Value, out: &mut Vec<SchemaMismatch>) {
    let old_ref = old.get("$ref").and_then(Value::as_str);
    let new_ref = new.get("$ref").and_then(Value::as_str);
    if let (Some(old_ref), Some(new_ref)) = (old_ref, new_ref)
        && old_ref != new_ref
    {
        out.push(SchemaMismatch::RefChanged {
            path: path.to_string(),
            old: old_ref.to_string(),
            new: new_ref.to_string(),
        });
        return;
    }

    let old_type = old.get("type").and_then(Value::as_str);
    let new_type = new.get("type").and_then(Value::as_str);
    if let (Some(old_type), Some(new_type)) = (old_type, new_type)
        && old_type != new_type
    {
        out.push(SchemaMismatch::TypeChanged {
            path: path.to_string(),
            old: old_type.to_string(),
            new: new_type.to_string(),
        });
        return;
    }

    if let Some(old_props) = old.get("properties").and_then(Value::as_object) {
        let new_props = new.get("properties").and_then(Value::as_object);
        for (prop_name, old_prop) in old_props {
            let prop_path = format!("{}.{}", path, prop_name);
            match new_props.and_then(|props| props.get(prop_name)) {
                None => {
                    if !is_marked_deprecated(old_prop) {
                        out.push(SchemaMismatch::PropertyMissing { path: prop_path });
                    }
                }
                Some(new_prop) => find_schema_mismatches(&prop_path, old_prop, new_prop, out),
            }
        }
    }

    if let (Some(old_items), Some(new_items)) = (old.get("items"), new.get("items")) {
        find_schema_mismatches(&format!("{}[]", path), old_items, new_items, out);
    }
}

/// A mismatch phrased as a before/after change, the break it is.
fn describe_change(mismatch: SchemaMismatch) -> CompatBreak {
    match mismatch {
        SchemaMismatch::RefChanged { path, old, new } => {
            let message = format!("'{}' changed $ref from '{}' to '{}'", path, old, new);
            CompatBreak::new(BreakKind::SchemaRefChanged, path, message)
        }
        SchemaMismatch::TypeChanged { path, old, new } => {
            let message = format!("'{}' changed type from '{}' to '{}'", path, old, new);
            CompatBreak::new(BreakKind::SchemaTypeChanged, path, message)
        }
        SchemaMismatch::PropertyMissing { path } => {
            let message = format!("Property '{}' was removed", path);
            CompatBreak::new(BreakKind::PropertyRemoved, path, message)
        }
    }
}

/// Recursively check that a payload schema change is backward-compatible,
/// phrasing a mismatch as a before/after change.
fn check_schema_compatible(path: &str, old: &Value, new: &Value) -> Result<(), String> {
    find_schema_mismatch(path, old, new).map_err(|m| describe_change(m).message)
}

/// A `publish`/`send` (PUB) message extracted from an AsyncAPI document, for
/// message-level channel contracts. Only messages
/// carrying an explicit identity (`name`, falling back to `title`) are returned;
/// unnamed messages have no cross-service identity and are skipped.
#[derive(Debug, Clone, PartialEq)]
pub struct PubMessage {
    /// Topic identity: the channel `address` (3.x) or the channel key (2.x).
    pub channel: String,
    /// Message identity: the message `name`, falling back to `title`.
    pub message_name: String,
    /// The message `payload` schema, re-serialized as YAML.
    pub payload_yaml: String,
    /// Whether the message (or its publishing operation) is marked deprecated.
    pub deprecated: bool,
}

/// Extract every named PUB (publish/send) message from an AsyncAPI 2.x or 3.x
/// document, used to register and validate message-level channel contracts.
///
/// Sanshain reads the AsyncAPI 2.x `publish` keyword from the **application's**
/// perspective (`publish` = this service publishes), matching its 3.x `send`
/// mapping. Note this is the inverse of the official 2.x spec, which defines
/// the keyword from the client's perspective.
pub fn extract_pub_messages(yaml_str: &str) -> Result<Vec<PubMessage>, String> {
    extract_messages(yaml_str, Direction::Pub)
}

/// Extract every named SUB (subscribe/receive) message — the mirror of
/// [`extract_pub_messages`], used to harvest a Producer's declared
/// subscriptions (ADR-0006). The returned [`PubMessage`]
/// describes the subscribed message; its fields (channel, message name,
/// payload) are direction-neutral. The same app-perspective reading applies:
/// `subscribe` (2.x) / `receive` (3.x) = this service subscribes.
pub fn extract_sub_messages(yaml_str: &str) -> Result<Vec<PubMessage>, String> {
    extract_messages(yaml_str, Direction::Sub)
}

/// Which side of a channel operation to read, from the application's
/// perspective: `Pub` = what this service publishes (2.x `publish` / 3.x
/// `send`), `Sub` = what it subscribes to (2.x `subscribe` / 3.x `receive`).
#[derive(Clone, Copy)]
enum Direction {
    Pub,
    Sub,
}

impl Direction {
    fn v2_keyword(self) -> &'static str {
        match self {
            Direction::Pub => "publish",
            Direction::Sub => "subscribe",
        }
    }
    fn v3_action(self) -> &'static str {
        match self {
            Direction::Pub => "send",
            Direction::Sub => "receive",
        }
    }
}

fn extract_messages(yaml_str: &str, dir: Direction) -> Result<Vec<PubMessage>, String> {
    let root: Value = crate::yaml::from_str(yaml_str)
        .map_err(|e| format!("Failed to parse AsyncAPI YAML: {}", e))?;
    let mut out = Vec::new();
    visit_messages(&root, dir, &mut |channel, message, op_deprecated| {
        if let Some(pm) = pub_message_from_node(channel, message, op_deprecated) {
            out.push(pm);
        }
    });
    Ok(out)
}

/// A message the contracts and the subscription harvest skip because it has
/// no identity: neither `name` nor `title` where the operation names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnnamedMessage {
    /// The channel `address` (3.x) or the channel key (2.x).
    pub channel: String,
    /// `PUB` or `SUB`, as the endpoint is stored.
    pub operation: &'static str,
}

/// Every message of a document that [`extract_pub_messages`] and
/// [`extract_sub_messages`] skip for want of a name: no message contract is
/// shared for it and no subscription harvested.
pub fn unnamed_messages(yaml_str: &str) -> Result<Vec<UnnamedMessage>, String> {
    let root: Value = crate::yaml::from_str(yaml_str)
        .map_err(|e| format!("Failed to parse AsyncAPI YAML: {}", e))?;
    let mut out = Vec::new();
    for (dir, operation) in [(Direction::Pub, "PUB"), (Direction::Sub, "SUB")] {
        visit_messages(&root, dir, &mut |channel, message, _| {
            if message_name(message).is_none() {
                out.push(UnnamedMessage {
                    channel: channel.to_string(),
                    operation,
                });
            }
        });
    }
    Ok(out)
}

/// Call `visit` with every message node of one direction: its channel, the
/// node, and whether its operation is marked deprecated.
fn visit_messages(root: &Value, dir: Direction, visit: &mut dyn FnMut(&str, &Value, bool)) {
    let version = root.get("asyncapi").and_then(Value::as_str).unwrap_or("");
    if version.starts_with("3.") {
        visit_messages_v3(root, dir, visit);
    } else {
        visit_messages_v2(root, dir, visit);
    }
}

fn visit_messages_v2(root: &Value, dir: Direction, visit: &mut dyn FnMut(&str, &Value, bool)) {
    let Some(channels) = root.get("channels").and_then(Value::as_object) else {
        return;
    };
    for (channel_name, channel_value) in channels {
        let channel = channel_name.as_str();
        let Some(operation) = channel_value.get(dir.v2_keyword()) else {
            continue;
        };
        let op_deprecated = is_marked_deprecated(operation);
        let Some(message) = operation.get("message") else {
            continue;
        };
        let message = follow_local_ref(root, message);
        let variants: Vec<&Value> = match message.get("oneOf").and_then(Value::as_array) {
            Some(one_of) => one_of.iter().collect(),
            None => vec![message],
        };
        for variant in variants {
            visit(channel, follow_local_ref(root, variant), op_deprecated);
        }
    }
}

/// The node a local `$ref` (`#/…`) chain ends at; the node itself when it is
/// no reference, or when the chain leaves the document, dangles or cycles.
fn follow_local_ref<'a>(root: &'a Value, node: &'a Value) -> &'a Value {
    let mut current = node;
    for _ in 0..32 {
        let Some(reference) = ref_of(current) else {
            return current;
        };
        match resolve_json_pointer(root, reference) {
            Some(target) => current = target,
            None => return node,
        }
    }
    node
}

fn visit_messages_v3(root: &Value, dir: Direction, visit: &mut dyn FnMut(&str, &Value, bool)) {
    let Some(operations) = root.get("operations").and_then(Value::as_object) else {
        return;
    };
    let channels = root.get("channels");
    for (_op_name, op) in operations {
        if op.get("action").and_then(Value::as_str) != Some(dir.v3_action()) {
            continue;
        }
        let op_deprecated = is_marked_deprecated(op);
        let Some(channel_ref) = op
            .get("channel")
            .and_then(|c| c.get("$ref"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        let Some(channel_key) = channel_ref.strip_prefix("#/channels/") else {
            continue;
        };
        let channel_node = channels.and_then(|chs| chs.get(channel_key));
        let channel_address = channel_node
            .and_then(|ch| ch.get("address"))
            .and_then(Value::as_str)
            .unwrap_or(channel_key);

        // Messages the operation publishes: explicit `messages` refs when
        // present, otherwise all messages declared on the referenced channel.
        if let Some(op_messages) = op.get("messages").and_then(Value::as_array) {
            for m_ref in op_messages {
                let Some(ref_str) = m_ref.get("$ref").and_then(Value::as_str) else {
                    continue;
                };
                if let Some(node) = resolve_json_pointer(root, ref_str) {
                    visit(channel_address, follow_local_ref(root, node), op_deprecated);
                }
            }
        } else if let Some(msgs) = channel_node
            .and_then(|ch| ch.get("messages"))
            .and_then(Value::as_object)
        {
            for (_k, node) in msgs {
                visit(channel_address, follow_local_ref(root, node), op_deprecated);
            }
        }
    }
}

/// A message's identity: its `name`, falling back to its `title`.
fn message_name(message: &Value) -> Option<&str> {
    message
        .get("name")
        .or_else(|| message.get("title"))
        .and_then(Value::as_str)
}

fn pub_message_from_node(
    channel: &str,
    message: &Value,
    op_deprecated: bool,
) -> Option<PubMessage> {
    let name = message_name(message)?;
    let payload = message.get("payload").cloned().unwrap_or(Value::Null);
    let payload_yaml = crate::yaml::to_string(&payload).ok()?;
    Some(PubMessage {
        channel: channel.to_string(),
        message_name: name.to_string(),
        payload_yaml,
        deprecated: op_deprecated || is_marked_deprecated(message),
    })
}

/// Resolve a local JSON pointer (`#/a/b/c`) against a document.
fn resolve_json_pointer<'a>(root: &'a Value, pointer: &str) -> Option<&'a Value> {
    let path = pointer.strip_prefix("#/")?;
    let mut node = root;
    for raw in path.split('/') {
        let key = raw.replace("~1", "/").replace("~0", "~");
        node = node.get(key.as_str())?;
    }
    Some(node)
}

/// Check that a change to a single message `payload` schema is
/// backward-compatible: removed non-deprecated properties and type/`$ref`
/// changes are breaking, additions are fine (same rules as
/// [`check_backward_compatibility`], applied at the payload root).
pub fn check_payload_compatible(
    old_payload_yaml: &str,
    new_payload_yaml: &str,
) -> Result<(), String> {
    let old: Value = crate::yaml::from_str(old_payload_yaml)
        .map_err(|e| format!("Failed to parse stored payload: {}", e))?;
    let new: Value = crate::yaml::from_str(new_payload_yaml)
        .map_err(|e| format!("Failed to parse submitted payload: {}", e))?;
    check_schema_compatible("payload", &old, &new)
}

/// Check a consumer's SUB payload (its *expectation*) is satisfiable by a
/// Producer's PUB `contract` payload (ADR-0006): every
/// property the expectation reads must exist in the contract with a compatible
/// type. A consumer expecting *less* than the contract guarantees is fine;
/// expecting a property, or a type, the contract does not guarantee is drift.
///
/// This is the role-swapped sibling of [`check_payload_compatible`]. The
/// contract plays the "new" schema (it must still provide everything) and the
/// expectation plays the "old" (what must remain available), so a property the
/// expectation reads but the contract lacks is reported as missing.
///
/// Deliberate leniency: an expectation property the consumer itself marks
/// `deprecated` may be absent from the contract without counting as drift —
/// the consumer has flagged that read as going away, so the contract not
/// guaranteeing it is the expected end state, not a surprise.
pub fn check_expectation_satisfied(
    contract_payload_yaml: &str,
    expectation_payload_yaml: &str,
) -> Result<(), String> {
    let contract: Value = crate::yaml::from_str(contract_payload_yaml)
        .map_err(|e| format!("Failed to parse contract payload: {}", e))?;
    let expectation: Value = crate::yaml::from_str(expectation_payload_yaml)
        .map_err(|e| format!("Failed to parse expectation payload: {}", e))?;
    // Phrase mismatches in the expectation→contract direction: the walk's
    // "old" is what the consumer reads, its "new" what the producer provides.
    // Reusing the compatibility wording here once produced backwards messages
    // ("Property was removed" for a property the contract never had).
    find_schema_mismatch("payload", &expectation, &contract).map_err(|m| match m {
        SchemaMismatch::PropertyMissing { path } => format!(
            "Consumer expects property '{}', which the contract does not provide",
            path
        ),
        SchemaMismatch::TypeChanged { path, old, new } => format!(
            "Consumer expects '{}' as type '{}', but the contract provides '{}'",
            path, old, new
        ),
        SchemaMismatch::RefChanged { path, old, new } => format!(
            "Consumer expects '{}' with $ref '{}', but the contract provides '{}'",
            path, old, new
        ),
    })
}

/// Two message payloads are semantically equal if their parsed YAML values are
/// equal (ignoring formatting and key-order differences).
pub fn payloads_equal(a_yaml: &str, b_yaml: &str) -> bool {
    match (
        crate::yaml::from_str::<Value>(a_yaml),
        crate::yaml::from_str::<Value>(b_yaml),
    ) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Convert the AsyncAPI channel snippets a require resolved into an OpenAPI
/// 3.0.3 document that carries only their message payload schemas — the
/// `format=openapi` answer, so a Consumer can generate DTOs with OpenAPI
/// tooling.
///
/// Only messages of the given snippets are kept, and only the schemas their
/// payloads reach (nested `$ref`s included), even though every snippet carries
/// the Producer's whole `components`. A payload given as
/// `$ref: '#/components/schemas/X'` keeps the name `X`; an inline payload
/// becomes `<MessageKey>Payload`. Every `$ref` of the output resolves inside
/// it: refs into `#/components/schemas/` stay, other local refs are hoisted
/// into a schema of their own. A name used for two different schemas, a
/// non-AsyncAPI `schemaFormat` (Avro, …) and an external `$ref` are errors —
/// the caller answers them `400`.
pub fn to_openapi_schemas(
    snippets: &[String],
    service: &str,
    version: &str,
) -> Result<String, String> {
    let mut schemas: BTreeMap<String, Value> = BTreeMap::new();
    for snippet in snippets {
        let root: Value = crate::yaml::from_str(snippet)
            .map_err(|e| format!("Failed to parse AsyncAPI YAML: {}", e))?;
        for message in kept_messages(&root)? {
            add_message_payload(&root, &message, &mut schemas)?;
        }
    }

    let schema_map: Mapping = schemas.into_iter().collect();
    let mut components = Mapping::new();
    components.insert("schemas".into(), Value::Object(schema_map));
    let mut info = Mapping::new();
    info.insert(
        "title".into(),
        Value::String(format!("{} message schemas", service)),
    );
    info.insert("version".into(), Value::String(version.to_string()));
    let mut doc = Mapping::new();
    doc.insert("openapi".into(), Value::String("3.0.3".to_string()));
    doc.insert("info".into(), Value::Object(info));
    doc.insert("paths".into(), Value::Object(Mapping::new()));
    doc.insert("components".into(), Value::Object(components));
    crate::yaml::to_string(&Value::Object(doc))
        .map_err(|e| format!("Failed to serialize OpenAPI document: {}", e))
}

/// A message a snippet keeps, with the key an inline payload is named after
/// (`None` when the message has none) and where it was found, for errors.
struct KeptMessage<'a> {
    key: Option<String>,
    node: &'a Value,
    location: String,
}

/// The messages of a snippet's operations: AsyncAPI 3.x operation `messages`
/// (or, without them, the referenced channel's `messages`), AsyncAPI 2.x
/// `publish`/`subscribe` `message` (including `oneOf` variants).
fn kept_messages(root: &Value) -> Result<Vec<KeptMessage<'_>>, String> {
    let version = root.get("asyncapi").and_then(Value::as_str).unwrap_or("");
    if version.starts_with("3.") {
        kept_messages_v3(root)
    } else {
        kept_messages_v2(root)
    }
}

fn kept_messages_v2(root: &Value) -> Result<Vec<KeptMessage<'_>>, String> {
    let mut out = Vec::new();
    let Some(channels) = root.get("channels").and_then(Value::as_object) else {
        return Ok(out);
    };
    for (channel_name, channel) in channels {
        let channel_name = channel_name.as_str();
        for op_key in ["publish", "subscribe"] {
            let Some(message) = channel.get(op_key).and_then(|op| op.get("message")) else {
                continue;
            };
            let variants: Vec<&Value> = match message.get("oneOf").and_then(Value::as_array) {
                Some(one_of) => one_of.iter().collect(),
                None => vec![message],
            };
            for variant in variants {
                let location = format!("{} {}", channel_name, op_key);
                let ref_key = ref_of(variant).map(last_pointer_segment);
                let node = deref(root, variant, &location)?;
                let key = ref_key.or_else(|| {
                    node.get("messageId")
                        .or_else(|| node.get("name"))
                        .and_then(Value::as_str)
                        .map(str::to_string)
                });
                out.push(KeptMessage {
                    key,
                    node,
                    location,
                });
            }
        }
    }
    Ok(out)
}

fn kept_messages_v3(root: &Value) -> Result<Vec<KeptMessage<'_>>, String> {
    let mut out = Vec::new();
    let Some(operations) = root.get("operations").and_then(Value::as_object) else {
        return Ok(out);
    };
    for (op_name, op) in operations {
        let op_name = op_name.as_str();
        if let Some(refs) = op.get("messages").and_then(Value::as_array) {
            for message in refs {
                let location = format!("operation {}", op_name);
                let key = ref_of(message).map(last_pointer_segment);
                let node = deref(root, message, &location)?;
                out.push(KeptMessage {
                    key,
                    node,
                    location,
                });
            }
            continue;
        }
        let Some(channel) = op.get("channel") else {
            continue;
        };
        let channel = deref(root, channel, &format!("operation {}", op_name))?;
        if let Some(messages) = channel.get("messages").and_then(Value::as_object) {
            for (key, message) in messages {
                let key = key.clone();
                let location = format!("operation {} message {}", op_name, key);
                let node = deref(root, message, &location)?;
                out.push(KeptMessage {
                    key: Some(key),
                    node,
                    location,
                });
            }
        }
    }
    Ok(out)
}

/// The `$ref` string of a node, when it is a reference.
fn ref_of(node: &Value) -> Option<&str> {
    node.get("$ref").and_then(Value::as_str)
}

/// The unescaped last segment of a JSON pointer (`#/a/b~1c` → `b/c`).
fn last_pointer_segment(pointer: &str) -> String {
    let raw = pointer.rsplit('/').next().unwrap_or_default();
    raw.replace("~1", "/").replace("~0", "~")
}

/// Follow `$ref`s (local only) until a non-reference node is reached.
fn deref<'a>(root: &'a Value, node: &'a Value, location: &str) -> Result<&'a Value, String> {
    let mut current = node;
    // A bounded walk: a reference cycle is reported instead of looping.
    for _ in 0..32 {
        let Some(reference) = ref_of(current) else {
            return Ok(current);
        };
        current = resolve_local_ref(root, reference, location)?;
    }
    Err(format!("{}: $ref chain is too long or cyclic", location))
}

fn resolve_local_ref<'a>(
    root: &'a Value,
    reference: &str,
    location: &str,
) -> Result<&'a Value, String> {
    if !reference.starts_with("#/") {
        return Err(format!(
            "{}: external $ref '{}' is not supported by format=openapi",
            location, reference
        ));
    }
    resolve_json_pointer(root, reference)
        .ok_or_else(|| format!("{}: $ref '{}' does not resolve", location, reference))
}

/// `schemaFormat` values that mean "an AsyncAPI schema" — the only ones an
/// OpenAPI document can carry over (the 2.x default and its 3.x spellings).
fn is_asyncapi_schema_format(format: &str) -> bool {
    format.starts_with("application/vnd.aai.asyncapi")
}

fn check_schema_format(node: &Value, location: &str) -> Result<(), String> {
    match node.get("schemaFormat").and_then(Value::as_str) {
        Some(format) if !is_asyncapi_schema_format(format) => Err(format!(
            "{}: payload schemaFormat '{}' cannot be converted, format=openapi supports AsyncAPI schemas only",
            location, format
        )),
        _ => Ok(()),
    }
}

/// An OpenAPI component name (`^[A-Za-z0-9._-]+$`) for a message key.
fn component_name(key: &str) -> String {
    key.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn add_message_payload(
    root: &Value,
    message: &KeptMessage<'_>,
    schemas: &mut BTreeMap<String, Value>,
) -> Result<(), String> {
    let location = &message.location;
    check_schema_format(message.node, location)?;
    let Some(mut payload) = message.node.get("payload") else {
        return Ok(());
    };
    // AsyncAPI 3.x Multi Format Schema Object: `{schemaFormat, schema}`.
    if payload.get("schemaFormat").is_some() && payload.get("schema").is_some() {
        check_schema_format(payload, location)?;
        if let Some(schema) = payload.get("schema") {
            payload = schema;
        }
    }

    if let Some(reference) = ref_of(payload)
        && let Some(name) = reference.strip_prefix("#/components/schemas/")
        && !name.contains('/')
    {
        let target = resolve_local_ref(root, reference, location)?;
        let name = name.replace("~1", "/").replace("~0", "~");
        return insert_schema(root, &name, target.clone(), schemas, location);
    }

    let Some(key) = &message.key else {
        return Err(format!(
            "{}: an inline payload needs a message key (component key, messageId or name) to be named",
            location
        ));
    };
    let name = format!("{}Payload", component_name(key));
    insert_schema(root, &name, payload.clone(), schemas, location)
}

/// Add a schema under `name` after rewriting its refs, then the schemas they
/// point at. The same name for an equal schema is a no-op (that also ends
/// recursive schemas); for a different one it is a clash.
fn insert_schema(
    root: &Value,
    name: &str,
    mut schema: Value,
    schemas: &mut BTreeMap<String, Value>,
    location: &str,
) -> Result<(), String> {
    let mut pending = Vec::new();
    rewrite_refs(root, &mut schema, &mut pending, location)?;
    match schemas.get(name) {
        Some(existing) if *existing == schema => return Ok(()),
        Some(_) => {
            return Err(format!(
                "{}: two different schemas would both be named '{}' — rename one of them in the AsyncAPI spec to use format=openapi",
                location, name
            ));
        }
        None => {
            schemas.insert(name.to_string(), schema);
        }
    }
    for (pending_name, pending_schema) in pending {
        insert_schema(root, &pending_name, pending_schema, schemas, location)?;
    }
    Ok(())
}

/// Collect every schema `node` references and rewrite refs that point outside
/// `#/components/schemas/` to a hoisted schema of their own.
fn rewrite_refs(
    root: &Value,
    node: &mut Value,
    pending: &mut Vec<(String, Value)>,
    location: &str,
) -> Result<(), String> {
    match node {
        Value::Object(map) => {
            if let Some(reference) = map.get("$ref").and_then(Value::as_str) {
                let reference = reference.to_string();
                let target = resolve_local_ref(root, &reference, location)?;
                match reference.strip_prefix("#/components/schemas/") {
                    Some(rest) => {
                        // `#/components/schemas/X/properties/y` resolves once
                        // the whole of `X` is carried over.
                        let segment = rest.split('/').next().unwrap_or_default();
                        let pointer = format!("#/components/schemas/{}", segment);
                        let whole = resolve_local_ref(root, &pointer, location)?;
                        let name = segment.replace("~1", "/").replace("~0", "~");
                        pending.push((name, whole.clone()));
                    }
                    None => {
                        let name = component_name(&last_pointer_segment(&reference));
                        pending.push((name.clone(), target.clone()));
                        map.insert(
                            "$ref".into(),
                            Value::String(format!("#/components/schemas/{}", name)),
                        );
                    }
                }
            }
            for (key, value) in map.iter_mut() {
                if key != "$ref" {
                    rewrite_refs(root, value, pending, location)?;
                }
            }
            Ok(())
        }
        Value::Array(items) => {
            for item in items {
                rewrite_refs(root, item, pending, location)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Classify the SemVer impact of an AsyncAPI change between two endpoint
/// snippets: breaking → `Major`, additive (new messages/properties) → `Minor`,
/// other textual change → `Patch`, identical → `None`.
pub fn analyze_impact(old_yaml: &str, new_yaml: &str) -> Impact {
    if check_backward_compatibility(old_yaml, new_yaml).is_err() {
        return Impact::Major;
    }
    // Role-swap: if treating the new document as the "old" one flags a removal,
    // then the real new document added a message/property -> a minor change.
    if check_backward_compatibility(new_yaml, old_yaml).is_err() {
        return Impact::Minor;
    }
    if old_yaml != new_yaml {
        return Impact::Patch;
    }
    Impact::None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_summary_reads_operation_message_or_channel_text() {
        let op_summary = "asyncapi: 2.6.0\nchannels:\n  orders.placed:\n    description: Channel prose.\n    publish:\n      summary: An order was placed\n";
        assert_eq!(
            channel_summary(op_summary).as_deref(),
            Some("An order was placed")
        );
        let message_summary = "asyncapi: 2.6.0\nchannels:\n  orders.placed:\n    subscribe:\n      message:\n        summary: Order placed event\n";
        assert_eq!(
            channel_summary(message_summary).as_deref(),
            Some("Order placed event")
        );
        let channel_description = "asyncapi: 2.6.0\nchannels:\n  orders.placed:\n    description: Every placed order. Once.\n    publish:\n      message:\n        payload: {}\n";
        assert_eq!(
            channel_summary(channel_description).as_deref(),
            Some("Every placed order.")
        );
        let v3 = "asyncapi: 3.0.0\nchannels:\n  orders:\n    address: orders.placed\noperations:\n  placed:\n    action: send\n    summary: Emits placed orders\n    channel:\n      $ref: '#/channels/orders'\n";
        assert_eq!(channel_summary(v3).as_deref(), Some("Emits placed orders"));
        let bare = "asyncapi: 2.6.0\nchannels:\n  orders.placed:\n    publish:\n      message:\n        payload: {}\n";
        assert_eq!(channel_summary(bare), None);
    }

    #[test]
    fn test_split_asyncapi_2_x() {
        let yaml = r#"
asyncapi: 2.6.0
info:
  title: Test
  version: 1.0.0
channels:
  user-created:
    publish:
      message:
        payload:
          type: object
    subscribe:
      message:
        payload:
          type: object
  order-placed:
    publish:
      message:
        payload:
          type: object
"#;
        let result = split_asyncapi(yaml).unwrap();
        assert_eq!(result.len(), 3);

        let user_created_pub = result
            .iter()
            .find(|s| s.channel == "user-created" && s.operation == "PUB")
            .unwrap();
        assert!(user_created_pub.yaml_content.contains("publish:"));
        assert!(!user_created_pub.yaml_content.contains("subscribe:"));
        assert!(user_created_pub.yaml_content.contains("asyncapi:"));
        assert!(user_created_pub.yaml_content.contains("2.6.0"));

        let order_placed_pub = result
            .iter()
            .find(|s| s.channel == "order-placed" && s.operation == "PUB")
            .unwrap();
        assert!(order_placed_pub.yaml_content.contains("order-placed"));
    }

    #[test]
    fn test_split_asyncapi_3_x() {
        let yaml = r#"
asyncapi: 3.0.0
info:
  title: Test
  version: 1.0.0
channels:
  UserSignup:
    address: user/signedup
    messages:
      UserMessage:
        payload:
          type: object
  OrderCreated:
    address: orders.created
    messages:
      OrderMessage:
        payload:
          type: object
operations:
  consumeUserSignups:
    action: receive
    channel:
      $ref: '#/channels/UserSignup'
  publishOrder:
    action: send
    channel:
      $ref: '#/channels/OrderCreated'
"#;
        let result = split_asyncapi(yaml).unwrap();
        assert_eq!(result.len(), 2);

        let user_sub = result
            .iter()
            .find(|s| s.channel == "user/signedup" && s.operation == "SUB")
            .unwrap();
        assert!(user_sub.yaml_content.contains("asyncapi:"));
        assert!(user_sub.yaml_content.contains("3.0.0"));
        assert!(user_sub.yaml_content.contains("UserSignup"));
        assert!(!user_sub.yaml_content.contains("OrderCreated"));

        let order_pub = result
            .iter()
            .find(|s| s.channel == "orders.created" && s.operation == "PUB")
            .unwrap();
        assert!(order_pub.yaml_content.contains("OrderCreated"));
        assert!(!order_pub.yaml_content.contains("UserSignup"));
    }

    #[test]
    fn test_split_asyncapi_3_x_fallback_to_channel_key() {
        let yaml = r#"
asyncapi: 3.0.0
info:
  title: Test
  version: 1.0.0
channels:
  notifications:
    messages:
      NotifMessage:
        payload:
          type: object
operations:
  sendNotification:
    action: send
    channel:
      $ref: '#/channels/notifications'
"#;
        let result = split_asyncapi(yaml).unwrap();
        assert_eq!(result.len(), 1);
        // Without an address field, falls back to channel key name
        assert_eq!(result[0].channel, "notifications");
        assert_eq!(result[0].operation, "PUB");
    }

    #[test]
    fn test_split_detects_deprecated_operations() {
        let v2 = r#"
asyncapi: 2.6.0
info: { title: T, version: 1.0.0 }
channels:
  old-events:
    publish:
      deprecated: true
      message:
        payload:
          type: object
  new-events:
    publish:
      message:
        payload:
          type: object
"#;
        let result = split_asyncapi(v2).unwrap();
        let old = result.iter().find(|s| s.channel == "old-events").unwrap();
        let new = result.iter().find(|s| s.channel == "new-events").unwrap();
        assert!(old.deprecated);
        assert!(!new.deprecated);

        let v3 = r#"
asyncapi: 3.0.0
info: { title: T, version: 1.0.0 }
channels:
  Legacy:
    address: legacy.topic
    messages:
      M:
        payload:
          type: object
operations:
  publishLegacy:
    action: send
    x-deprecated: true
    channel:
      $ref: '#/channels/Legacy'
"#;
        let result = split_asyncapi(v3).unwrap();
        assert_eq!(result.len(), 1);
        assert!(result[0].deprecated);
    }

    const COMPAT_BASE: &str = r#"
asyncapi: 2.6.0
info: { title: T, version: 1.0.0 }
channels:
  user-created:
    publish:
      message:
        name: UserCreated
        payload:
          type: object
          properties:
            id: { type: string }
            age: { type: integer }
"#;

    #[test]
    fn test_compat_identical_and_additive_ok() {
        assert_eq!(
            check_backward_compatibility(COMPAT_BASE, COMPAT_BASE),
            Ok(())
        );

        let added = COMPAT_BASE.replace(
            "age: { type: integer }",
            "age: { type: integer }\n            email: { type: string }",
        );
        assert_eq!(check_backward_compatibility(COMPAT_BASE, &added), Ok(()));
    }

    #[test]
    fn test_compat_removed_property_is_breaking() {
        let removed = COMPAT_BASE.replace("            age: { type: integer }\n", "");
        let err = check_backward_compatibility(COMPAT_BASE, &removed).unwrap_err();
        assert_eq!(
            err,
            "Property 'user-created/publish/UserCreated.payload.age' was removed"
        );
    }

    #[test]
    fn collect_backward_breaks_lists_every_break() {
        let changed = COMPAT_BASE
            .replace("            age: { type: integer }\n", "")
            .replace("id: { type: string }", "id: { type: integer }");
        let breaks = collect_backward_breaks(COMPAT_BASE, &changed).unwrap();
        let found: Vec<(BreakKind, &str)> = breaks
            .iter()
            .map(|b| (b.kind, b.location.as_str()))
            .collect();
        assert_eq!(found.len(), 2, "{breaks:?}");
        assert!(found.contains(&(
            BreakKind::PropertyRemoved,
            "user-created/publish/UserCreated.payload.age"
        )));
        assert!(found.contains(&(
            BreakKind::SchemaTypeChanged,
            "user-created/publish/UserCreated.payload.id"
        )));

        let gone = COMPAT_BASE.replace(
            "        payload:\n          type: object\n          properties:\n            id: { type: string }\n            age: { type: integer }\n",
            "",
        );
        let breaks = collect_backward_breaks(COMPAT_BASE, &gone).unwrap();
        assert_eq!(
            breaks,
            vec![CompatBreak::new(
                BreakKind::PayloadRemoved,
                "user-created/publish/UserCreated.payload",
                "Payload of message 'user-created/publish/UserCreated' was removed",
            )]
        );
    }

    #[test]
    fn test_compat_removed_deprecated_property_ok() {
        let base = COMPAT_BASE.replace(
            "age: { type: integer }",
            "age: { type: integer, deprecated: true }",
        );
        let removed = base.replace("            age: { type: integer, deprecated: true }\n", "");
        assert_eq!(check_backward_compatibility(&base, &removed), Ok(()));
    }

    #[test]
    fn test_compat_type_change_is_breaking() {
        let changed = COMPAT_BASE.replace("age: { type: integer }", "age: { type: string }");
        let err = check_backward_compatibility(COMPAT_BASE, &changed).unwrap_err();
        assert_eq!(
            err,
            "'user-created/publish/UserCreated.payload.age' changed type from 'integer' to 'string'"
        );
    }

    #[test]
    fn test_compat_removed_message_is_breaking_unless_deprecated() {
        let two_messages = r#"
asyncapi: 3.0.0
info: { title: T, version: 1.0.0 }
channels:
  Events:
    address: events
    messages:
      Kept:
        payload: { type: object }
      Dropped:
        payload: { type: object }
"#;
        let one_message = r#"
asyncapi: 3.0.0
info: { title: T, version: 1.0.0 }
channels:
  Events:
    address: events
    messages:
      Kept:
        payload: { type: object }
"#;
        let err = check_backward_compatibility(two_messages, one_message).unwrap_err();
        assert_eq!(err, "Message 'Events/Dropped' was removed");

        let deprecated = two_messages.replace(
            "      Dropped:\n",
            "      Dropped:\n        deprecated: true\n",
        );
        assert_eq!(
            check_backward_compatibility(&deprecated, one_message),
            Ok(())
        );
    }

    // --- item #20: PUB message extraction and contract helpers ---

    #[test]
    fn extract_pub_messages_v2_named_publish_only() {
        let yaml = r#"
asyncapi: 2.6.0
info: { title: T, version: 1.0.0 }
channels:
  orders:
    publish:
      message:
        name: OrderPlaced
        payload: { type: object }
    subscribe:
      message:
        name: OrderShipped
        payload: { type: object }
"#;
        let msgs = extract_pub_messages(yaml).unwrap();
        // Only the publish message is harvested; subscribe is ignored.
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].channel, "orders");
        assert_eq!(msgs[0].message_name, "OrderPlaced");
        assert!(!msgs[0].deprecated);
    }

    #[test]
    fn extract_pub_messages_v2_oneof_and_title_fallback() {
        let yaml = r#"
asyncapi: 2.6.0
info: { title: T, version: 1.0.0 }
channels:
  events:
    publish:
      message:
        oneOf:
          - name: Created
            payload: { type: object }
          - title: Updated
            payload: { type: object }
          - payload: { type: object }
"#;
        let mut msgs = extract_pub_messages(yaml).unwrap();
        msgs.sort_by(|a, b| a.message_name.cmp(&b.message_name));
        // The unnamed (no name/title) variant is skipped.
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].message_name, "Created");
        assert_eq!(msgs[1].message_name, "Updated");
    }

    #[test]
    fn extract_pub_messages_v3_send_only_with_address() {
        let yaml = r#"
asyncapi: 3.0.0
info: { title: T, version: 1.0.0 }
channels:
  OrderCreated:
    address: orders.created
    messages:
      OrderMessage:
        name: OrderPlaced
        payload: { type: object }
  UserSignup:
    address: user/signedup
    messages:
      UserMessage:
        name: UserSignedUp
        payload: { type: object }
operations:
  publishOrder:
    action: send
    channel: { $ref: '#/channels/OrderCreated' }
  consumeUser:
    action: receive
    channel: { $ref: '#/channels/UserSignup' }
"#;
        let msgs = extract_pub_messages(yaml).unwrap();
        // Only the `send` operation's message, keyed by channel address.
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].channel, "orders.created");
        assert_eq!(msgs[0].message_name, "OrderPlaced");
    }

    #[test]
    fn extract_messages_v2_follow_local_message_refs_also_inside_one_of() {
        let yaml = r#"
asyncapi: 2.6.0
info: { title: T, version: 1.0.0 }
channels:
  orders:
    publish:
      message:
        $ref: '#/components/messages/OrderPlaced'
  events:
    publish:
      message:
        oneOf:
          - $ref: '#/components/messages/Created'
          - $ref: 'external.yaml#/components/messages/Remote'
          - $ref: '#/components/messages/Missing'
    subscribe:
      message:
        $ref: '#/components/messages/Both'
components:
  messages:
    OrderPlaced:
      name: OrderPlaced
      payload: { type: object, properties: { id: { type: string } } }
    Created:
      $ref: '#/components/messages/CreatedV1'
    CreatedV1:
      title: Created
      deprecated: true
      payload: { type: object }
    Both:
      oneOf:
        - $ref: '#/components/messages/Shipped'
    Shipped:
      name: Shipped
      payload: { type: string }
"#;
        let pubs: Vec<(String, String, bool)> = extract_pub_messages(yaml)
            .unwrap()
            .into_iter()
            .map(|m| (m.channel, m.message_name, m.deprecated))
            .collect();
        assert_eq!(
            pubs,
            [
                ("orders".to_string(), "OrderPlaced".to_string(), false),
                ("events".to_string(), "Created".to_string(), true),
            ],
            "external and dangling refs stay unresolved and unnamed"
        );
        let placed = extract_pub_messages(yaml).unwrap();
        assert_eq!(
            placed[0].payload_yaml,
            "type: object\nproperties:\n  id:\n    type: string\n"
        );
        let subs = extract_sub_messages(yaml).unwrap();
        assert_eq!(subs.len(), 1);
        assert_eq!(subs[0].channel, "events");
        assert_eq!(subs[0].message_name, "Shipped");
        assert_eq!(subs[0].payload_yaml, "type: string\n");
    }

    #[test]
    fn extract_messages_v3_follow_channel_message_refs() {
        let yaml = r#"
asyncapi: 3.0.0
info: { title: T, version: 1.0.0 }
channels:
  placed:
    address: orders.placed
    messages:
      placed: { $ref: '#/components/messages/OrderPlaced' }
  shipped:
    address: orders.shipped
    messages:
      shipped: { $ref: '#/components/messages/OrderShipped' }
operations:
  send:
    action: send
    channel: { $ref: '#/channels/placed' }
  receive:
    action: receive
    channel: { $ref: '#/channels/shipped' }
    messages:
      - $ref: '#/channels/shipped/messages/shipped'
components:
  messages:
    OrderPlaced: { name: OrderPlaced, payload: { type: object } }
    OrderShipped: { name: OrderShipped, payload: { type: object } }
"#;
        let pubs = extract_pub_messages(yaml).unwrap();
        assert_eq!(pubs.len(), 1);
        assert_eq!(pubs[0].channel, "orders.placed");
        assert_eq!(pubs[0].message_name, "OrderPlaced");
        let subs = extract_sub_messages(yaml).unwrap();
        assert_eq!(subs.len(), 1);
        assert_eq!(subs[0].channel, "orders.shipped");
        assert_eq!(subs[0].message_name, "OrderShipped");
        assert!(unnamed_messages(yaml).unwrap().is_empty());
    }

    #[test]
    fn extract_pub_messages_skips_unnamed() {
        let yaml = r#"
asyncapi: 2.6.0
info: { title: T, version: 1.0.0 }
channels:
  orders:
    publish:
      message:
        payload: { type: object }
"#;
        assert!(extract_pub_messages(yaml).unwrap().is_empty());
    }

    #[test]
    fn extract_pub_messages_marks_deprecated() {
        let yaml = r#"
asyncapi: 2.6.0
info: { title: T, version: 1.0.0 }
channels:
  orders:
    publish:
      deprecated: true
      message:
        name: OrderPlaced
        payload: { type: object }
"#;
        let msgs = extract_pub_messages(yaml).unwrap();
        assert_eq!(msgs.len(), 1);
        assert!(msgs[0].deprecated);
    }

    #[test]
    fn check_payload_compatible_accepts_additions_rejects_removals() {
        let old = "type: object\nproperties:\n  id: { type: string }\n";
        let widened =
            "type: object\nproperties:\n  id: { type: string }\n  name: { type: string }\n";
        assert_eq!(check_payload_compatible(old, widened), Ok(()));

        let removed = "type: object\nproperties:\n  other: { type: string }\n";
        assert!(check_payload_compatible(old, removed).is_err());

        let retyped = "type: object\nproperties:\n  id: { type: integer }\n";
        assert!(check_payload_compatible(old, retyped).is_err());

        // Removing a property that was marked deprecated is allowed.
        let old_dep = "type: object\nproperties:\n  id: { type: string }\n  legacy: { type: string, deprecated: true }\n";
        assert_eq!(check_payload_compatible(old_dep, old), Ok(()));
    }

    #[test]
    fn payloads_equal_ignores_formatting() {
        let a = "type: object\nproperties:\n  id: { type: string }\n";
        let b = "properties:\n  id:\n    type: string\ntype: object\n";
        assert!(payloads_equal(a, b));

        let c = "type: object\nproperties:\n  id: { type: integer }\n";
        assert!(!payloads_equal(a, c));
    }

    #[test]
    fn analyze_impact_classifies_changes() {
        let base = r#"
asyncapi: 2.6.0
info: { title: T, version: 1.0.0 }
channels:
  orders:
    publish:
      message:
        name: OrderPlaced
        payload:
          type: object
          properties:
            id: { type: string }
"#;
        assert_eq!(analyze_impact(base, base), Impact::None);

        let added = base.replace(
            "            id: { type: string }\n",
            "            id: { type: string }\n            name: { type: string }\n",
        );
        assert_eq!(analyze_impact(base, &added), Impact::Minor);

        let removed = base.replace("            id: { type: string }\n", "");
        assert_eq!(analyze_impact(base, &removed), Impact::Major);

        let doc_only = base.replace("title: T", "title: Titled");
        assert_eq!(analyze_impact(base, &doc_only), Impact::Patch);
    }

    // --- SUB harvesting (ADR-0006) ---

    #[test]
    fn extract_sub_messages_v2_named_subscribe_only() {
        // Same fixture as the PUB test: harvesting SUB must pick the mirror
        // operation — the subscribe message, never the publish one.
        let yaml = r#"
asyncapi: 2.6.0
info: { title: T, version: 1.0.0 }
channels:
  orders:
    publish:
      message:
        name: OrderPlaced
        payload: { type: object }
    subscribe:
      message:
        name: OrderShipped
        payload: { type: object }
"#;
        let msgs = extract_sub_messages(yaml).unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].channel, "orders");
        assert_eq!(msgs[0].message_name, "OrderShipped");
    }

    #[test]
    fn extract_sub_messages_empty_when_only_publish() {
        let yaml = r#"
asyncapi: 2.6.0
info: { title: T, version: 1.0.0 }
channels:
  orders:
    publish:
      message:
        name: OrderPlaced
        payload: { type: object }
"#;
        assert!(extract_sub_messages(yaml).unwrap().is_empty());
    }

    #[test]
    fn extract_sub_messages_v3_receive_only_with_address() {
        let yaml = r#"
asyncapi: 3.0.0
info: { title: T, version: 1.0.0 }
channels:
  OrderShipped:
    address: orders.shipped
    messages:
      ShipMessage:
        name: OrderShipped
        payload: { type: object }
operations:
  publishOrder:
    action: send
    channel: { $ref: '#/channels/OrderShipped' }
  consumeShipped:
    action: receive
    channel: { $ref: '#/channels/OrderShipped' }
"#;
        let msgs = extract_sub_messages(yaml).unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].channel, "orders.shipped");
        assert_eq!(msgs[0].message_name, "OrderShipped");
    }

    #[test]
    fn expectation_reading_a_subset_is_satisfied() {
        let contract =
            "type: object\nproperties:\n  id: { type: string }\n  name: { type: string }\n";
        let expectation = "type: object\nproperties:\n  id: { type: string }\n";
        assert_eq!(check_expectation_satisfied(contract, expectation), Ok(()));
    }

    #[test]
    fn expectation_equal_to_contract_is_satisfied() {
        let schema = "type: object\nproperties:\n  id: { type: string }\n";
        assert_eq!(check_expectation_satisfied(schema, schema), Ok(()));
    }

    #[test]
    fn expectation_of_a_property_the_contract_lacks_is_drift() {
        let contract = "type: object\nproperties:\n  id: { type: string }\n";
        let expectation =
            "type: object\nproperties:\n  id: { type: string }\n  ssn: { type: string }\n";
        let err = check_expectation_satisfied(contract, expectation).unwrap_err();
        assert_eq!(
            err,
            "Consumer expects property 'payload.ssn', which the contract does not provide"
        );
    }

    #[test]
    fn expectation_of_an_incompatible_type_is_drift() {
        let contract = "type: object\nproperties:\n  id: { type: string }\n";
        let expectation = "type: object\nproperties:\n  id: { type: integer }\n";
        let err = check_expectation_satisfied(contract, expectation).unwrap_err();
        // Direction matters: the consumer's expected type first, the
        // contract's actual type second — not the compatibility-check wording.
        assert_eq!(
            err,
            "Consumer expects 'payload.id' as type 'integer', but the contract provides 'string'"
        );
    }

    // The documented leniency: an expectation property the consumer itself
    // marks deprecated may be absent from the contract without drift.
    #[test]
    fn deprecated_expectation_property_absent_from_contract_is_not_drift() {
        let contract = "type: object\nproperties:\n  id: { type: string }\n";
        let expectation = "type: object\nproperties:\n  id: { type: string }\n  legacy:\n    type: string\n    deprecated: true\n";
        assert_eq!(check_expectation_satisfied(contract, expectation), Ok(()));
    }

    #[test]
    fn expectation_drift_is_detected_in_a_nested_property() {
        let contract = "type: object\nproperties:\n  meta:\n    type: object\n    properties:\n      a: { type: string }\n";
        let expectation = "type: object\nproperties:\n  meta:\n    type: object\n    properties:\n      b: { type: string }\n";
        let err = check_expectation_satisfied(contract, expectation).unwrap_err();
        assert!(
            err.contains('b'),
            "error should name the nested missing property: {err}"
        );
    }

    // ---- format=openapi (to_openapi_schemas) ----

    const V2_EVENTS: &str = r#"
asyncapi: 2.6.0
info:
  title: Events
  version: 1.4.0
channels:
  user.created:
    publish:
      message:
        $ref: '#/components/messages/UserCreated'
  order.placed:
    subscribe:
      message:
        messageId: OrderPlaced
        payload:
          type: object
          properties:
            order:
              $ref: '#/components/schemas/Order'
            orderId:
              $ref: '#/components/schemas/Order/properties/id'
components:
  messages:
    UserCreated:
      payload:
        $ref: '#/components/schemas/User'
  schemas:
    User:
      type: object
      properties:
        address:
          $ref: '#/components/schemas/Address'
    Address:
      type: object
      properties:
        street:
          type: string
    Order:
      type: object
      properties:
        id:
          type: string
    Unused:
      type: object
"#;

    const V3_EVENTS: &str = r#"
asyncapi: 3.0.0
info:
  title: Events
  version: 2.0.0
channels:
  userSignedUp:
    address: user/signedup
    messages:
      UserSignedUp:
        $ref: '#/components/messages/UserSignedUp'
  orderShipped:
    address: order/shipped
    messages:
      orderShipped:
        payload:
          schemaFormat: application/vnd.aai.asyncapi+json;version=3.0.0
          schema:
            type: object
            properties:
              parcel:
                $ref: '#/components/schemas/Parcel'
operations:
  sendUserSignedUp:
    action: send
    channel:
      $ref: '#/channels/userSignedUp'
    messages:
      - $ref: '#/channels/userSignedUp/messages/UserSignedUp'
  receiveOrderShipped:
    action: receive
    channel:
      $ref: '#/channels/orderShipped'
components:
  messages:
    UserSignedUp:
      payload:
        $ref: '#/components/schemas/User'
  schemas:
    User:
      type: object
      properties:
        id:
          type: string
    Parcel:
      type: object
      properties:
        weight:
          type: number
    Unused:
      type: object
"#;

    fn snippets_of(spec: &str) -> Vec<String> {
        split_asyncapi(spec)
            .unwrap()
            .into_iter()
            .map(|s| s.yaml_content)
            .collect()
    }

    fn snippet_for(spec: &str, channel: &str) -> Vec<String> {
        split_asyncapi(spec)
            .unwrap()
            .into_iter()
            .filter(|s| s.channel == channel)
            .map(|s| s.yaml_content)
            .collect()
    }

    fn schema_names(doc: &Value) -> Vec<String> {
        doc["components"]["schemas"]
            .as_object()
            .unwrap()
            .keys()
            .map(|k| k.to_string())
            .collect()
    }

    /// Every `$ref` anywhere in `node`.
    fn all_refs(node: &Value, out: &mut Vec<String>) {
        match node {
            Value::Object(map) => {
                for (key, value) in map {
                    if key == "$ref" {
                        out.push(value.as_str().unwrap().to_string());
                    } else {
                        all_refs(value, out);
                    }
                }
            }
            Value::Array(items) => items.iter().for_each(|i| all_refs(i, out)),
            _ => {}
        }
    }

    fn assert_refs_resolve(doc: &Value) {
        let mut refs = Vec::new();
        all_refs(doc, &mut refs);
        for reference in refs {
            assert!(
                resolve_json_pointer(doc, &reference).is_some(),
                "$ref '{reference}' does not resolve in {doc:?}"
            );
        }
    }

    fn convert(snippets: &[String]) -> Value {
        let yaml = to_openapi_schemas(snippets, "events", "1.4.0").unwrap();
        crate::yaml::from_str(&yaml).unwrap()
    }

    #[test]
    fn openapi_format_v2_has_the_openapi_header() {
        let yaml = to_openapi_schemas(&snippets_of(V2_EVENTS), "events", "1.4.0").unwrap();
        assert!(yaml.starts_with("openapi: \"3.0.3\"\n"), "got: {yaml}");
        let doc: Value = crate::yaml::from_str(&yaml).unwrap();
        assert_eq!(
            doc["info"]["title"].as_str(),
            Some("events message schemas")
        );
        assert_eq!(doc["info"]["version"].as_str(), Some("1.4.0"));
        assert_eq!(doc["paths"], Value::Object(Mapping::new()));
    }

    #[test]
    fn openapi_format_v2_keeps_ref_names_names_inline_payloads_and_follows_nested_refs() {
        let doc = convert(&snippets_of(V2_EVENTS));
        assert_eq!(
            schema_names(&doc),
            vec!["Address", "Order", "OrderPlacedPayload", "User"],
            "Unused is not reachable from any message"
        );
        assert_eq!(
            doc["components"]["schemas"]["OrderPlacedPayload"]["properties"]["order"]["$ref"]
                .as_str(),
            Some("#/components/schemas/Order")
        );
        assert_refs_resolve(&doc);
    }

    #[test]
    fn openapi_format_filtered_require_keeps_only_reachable_schemas() {
        let doc = convert(&snippet_for(V2_EVENTS, "user.created"));
        assert_eq!(schema_names(&doc), vec!["Address", "User"]);
        assert_refs_resolve(&doc);
    }

    #[test]
    fn openapi_format_v3_reads_operation_and_channel_messages() {
        let doc = convert(&snippets_of(V3_EVENTS));
        assert_eq!(
            schema_names(&doc),
            vec!["Parcel", "User", "orderShippedPayload"]
        );
        // The default Multi Format Schema Object is unwrapped to its schema.
        assert_eq!(
            doc["components"]["schemas"]["orderShippedPayload"]["properties"]["parcel"]["$ref"]
                .as_str(),
            Some("#/components/schemas/Parcel")
        );
        assert_refs_resolve(&doc);

        let filtered = convert(&snippet_for(V3_EVENTS, "user/signedup"));
        assert_eq!(schema_names(&filtered), vec!["User"]);
    }

    #[test]
    fn openapi_format_same_schema_reached_twice_is_not_a_clash() {
        let mut snippets = snippets_of(V2_EVENTS);
        snippets.extend(snippets_of(V2_EVENTS));
        let doc = convert(&snippets);
        assert_eq!(schema_names(&doc).len(), 4);
    }

    #[test]
    fn openapi_format_name_clash_is_an_error_naming_the_schema() {
        let spec = r#"
asyncapi: 2.6.0
info: {title: Clash, version: 1.0.0}
channels:
  user:
    publish:
      message:
        name: User
        payload:
          type: object
          properties:
            id: {type: string}
components:
  schemas:
    UserPayload:
      type: string
    Holder:
      type: object
      properties:
        p: {$ref: '#/components/schemas/UserPayload'}
  messages:
    Other:
      payload: {$ref: '#/components/schemas/Holder'}
"#;
        let mut snippets = snippets_of(spec);
        snippets.push(
            "asyncapi: 2.6.0\nchannels:\n  other:\n    publish:\n      message:\n        payload:\n          $ref: '#/components/schemas/Holder'\ncomponents:\n  schemas:\n    Holder:\n      type: object\n      properties:\n        p: {$ref: '#/components/schemas/UserPayload'}\n    UserPayload:\n      type: string\n"
                .to_string(),
        );
        let err = to_openapi_schemas(&snippets, "clash", "1.0.0").unwrap_err();
        assert!(err.contains("'UserPayload'"), "got: {err}");
    }

    #[test]
    fn openapi_format_rejects_avro_payloads_in_v2_and_v3() {
        let v2 = r#"
asyncapi: 2.6.0
info: {title: Avro, version: 1.0.0}
channels:
  user:
    publish:
      message:
        name: User
        schemaFormat: application/vnd.apache.avro;version=1.9.0
        payload:
          type: record
          name: User
          fields: []
"#;
        let err = to_openapi_schemas(&snippets_of(v2), "avro", "1.0.0").unwrap_err();
        assert!(
            err.contains("application/vnd.apache.avro;version=1.9.0"),
            "got: {err}"
        );

        let v3 = r#"
asyncapi: 3.0.0
info: {title: Avro, version: 1.0.0}
channels:
  user:
    messages:
      User:
        payload:
          schemaFormat: application/vnd.apache.avro+json;version=1.9.0
          schema: {type: record, name: User, fields: []}
operations:
  sendUser:
    action: send
    channel: {$ref: '#/channels/user'}
"#;
        let err = to_openapi_schemas(&snippets_of(v3), "avro", "1.0.0").unwrap_err();
        assert!(err.contains("avro"), "got: {err}");
    }

    #[test]
    fn openapi_format_hoists_refs_outside_components_schemas() {
        let spec = r#"
asyncapi: 2.6.0
info: {title: Hoist, version: 1.0.0}
channels:
  pay:
    publish:
      message:
        name: Payment
        payload:
          type: object
          properties:
            amount: {$ref: '#/x-shared/Money'}
x-shared:
  Money:
    type: object
    properties:
      cents: {type: integer}
"#;
        let doc = convert(&snippets_of(spec));
        assert_eq!(schema_names(&doc), vec!["Money", "PaymentPayload"]);
        assert_eq!(
            doc["components"]["schemas"]["PaymentPayload"]["properties"]["amount"]["$ref"].as_str(),
            Some("#/components/schemas/Money")
        );
        assert_refs_resolve(&doc);
    }

    #[test]
    fn openapi_format_rejects_external_and_dangling_refs() {
        let external = "asyncapi: 2.6.0\nchannels:\n  a:\n    publish:\n      message:\n        name: A\n        payload: {$ref: 'common.yaml#/User'}\n";
        let err = to_openapi_schemas(&[external.to_string()], "s", "1.0.0").unwrap_err();
        assert!(
            err.contains("external $ref 'common.yaml#/User'"),
            "got: {err}"
        );

        let dangling = "asyncapi: 2.6.0\nchannels:\n  a:\n    publish:\n      message:\n        name: A\n        payload: {$ref: '#/components/schemas/Missing'}\n";
        let err = to_openapi_schemas(&[dangling.to_string()], "s", "1.0.0").unwrap_err();
        assert!(err.contains("does not resolve"), "got: {err}");
    }

    #[test]
    fn openapi_format_inline_payload_without_a_key_is_an_error() {
        let spec = "asyncapi: 2.6.0\nchannels:\n  a:\n    publish:\n      message:\n        payload: {type: string}\n";
        let err = to_openapi_schemas(&[spec.to_string()], "s", "1.0.0").unwrap_err();
        assert!(err.contains("needs a message key"), "got: {err}");
    }

    #[test]
    fn openapi_format_component_names_are_sanitized() {
        assert_eq!(component_name("user/signed up"), "user_signed_up");
        assert_eq!(component_name("Order.v1-x_y"), "Order.v1-x_y");
    }
}

#[cfg(test)]
mod review_finding_tests {
    use super::*;

    #[test]
    fn absolute_server_urls_reads_url_in_2x_and_host_in_3x() {
        let v2 = "asyncapi: 2.6.0\ninfo: { title: t, version: 1.0.0 }\nservers:\n  prod: { url: 'kafka.corp.example:9092', protocol: kafka }\n  local: { url: '/broker', protocol: ws }\n  env: { url: '{host}:9092', protocol: kafka }\nchannels: {}\n";
        assert_eq!(
            absolute_server_urls(v2),
            vec![(
                "servers.prod.url".to_string(),
                "kafka.corp.example:9092".to_string()
            )]
        );
        let v3 = "asyncapi: 3.0.0\ninfo: { title: t, version: 1.0.0 }\nservers:\n  prod: { host: 'broker.corp.example', protocol: amqp }\n  env: { host: '{host}', protocol: amqp }\nchannels: {}\noperations: {}\n";
        assert_eq!(
            absolute_server_urls(v3),
            vec![(
                "servers.prod.host".to_string(),
                "broker.corp.example".to_string()
            )]
        );
        assert!(absolute_server_urls("asyncapi: 2.6.0\nchannels: {}\n").is_empty());
    }

    #[test]
    fn unnamed_messages_are_the_ones_the_contracts_skip() {
        let v2 = "asyncapi: 2.6.0\ninfo: { title: t, version: 1.0.0 }\nchannels:\n  orders:\n    publish:\n      message:\n        oneOf:\n          - name: OrderPlaced\n            payload: { type: object }\n          - payload: { type: string }\n    subscribe:\n      message:\n        oneOf:\n          - $ref: '#/components/messages/Ack'\n          - $ref: 'other.yaml#/components/messages/Nack'\n  audit:\n    publish:\n      message:\n        title: Audit entry\n        payload: { type: object }\ncomponents:\n  messages:\n    Ack: { name: Ack, payload: { type: object } }\n";
        assert_eq!(
            unnamed_messages(v2).unwrap(),
            vec![
                UnnamedMessage {
                    channel: "orders".to_string(),
                    operation: "PUB",
                },
                UnnamedMessage {
                    channel: "orders".to_string(),
                    operation: "SUB",
                },
            ],
            "the referenced Ack is named; only the external $ref stays unresolved"
        );
        let named: Vec<String> = extract_pub_messages(v2)
            .unwrap()
            .into_iter()
            .map(|m| m.message_name)
            .collect();
        assert_eq!(named, ["OrderPlaced", "Audit entry"]);

        let v3 = "asyncapi: 3.0.0\ninfo: { title: t, version: 1.0.0 }\nchannels:\n  placed:\n    address: orders.placed\n    messages:\n      placed: { payload: { type: object } }\noperations:\n  send:\n    action: send\n    channel: { $ref: '#/channels/placed' }\n";
        assert_eq!(
            unnamed_messages(v3).unwrap(),
            vec![UnnamedMessage {
                channel: "orders.placed".to_string(),
                operation: "PUB",
            }],
            "a 3.x message key is not its name"
        );
        assert!(unnamed_messages("not: [valid").is_err());
    }
}
