use anyhow::{Context, Result};
use clap::Parser;
use std::fs;
use std::path::PathBuf;
use swayipc::{Connection, Event, EventType, Node, NodeLayout, NodeType};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Parser, Debug, Clone)]
#[command(name = "autotiling", version = VERSION)]
#[command(about = "Automatic tiling for sway and i3 window managers")]
struct Args {
    #[arg(short, long)]
    debug: bool,

    #[arg(short, long, value_name = "OUTPUT")]
    outputs: Vec<String>,

    #[arg(short, long, value_name = "WORKSPACE")]
    workspaces: Vec<String>,

    #[arg(short, long, default_value = "0")]
    limit: usize,

    #[arg(long, default_value = "1.0")]
    splitwidth: f64,

    #[arg(long, default_value = "1.0")]
    splitheight: f64,

    #[arg(long, default_value = "1.0")]
    splitratio: f64,

    #[arg(short, long, value_name = "EVENT")]
    events: Vec<String>,
}

struct Config {
    debug: bool,
    outputs: Vec<String>,
    workspaces: Vec<String>,
    depth_limit: usize,
    splitwidth: f64,
    splitheight: f64,
    splitratio: f64,
}

impl From<Args> for Config {
    fn from(args: Args) -> Self {
        Self {
            debug: args.debug,
            outputs: args.outputs,
            workspaces: args.workspaces,
            depth_limit: args.limit,
            splitwidth: args.splitwidth,
            splitheight: args.splitheight,
            splitratio: args.splitratio,
        }
    }
}

fn main() -> Result<()> {
    let mut args = Args::parse();

    if args.events.is_empty() {
        args.events = vec!["window".to_string(), "mode".to_string()];
    }

    let config = Config::from(args.clone());

    if config.debug {
        if !config.outputs.is_empty() {
            eprintln!("Active on outputs: {}", config.outputs.join(","));
        }
        if !config.workspaces.is_empty() {
            eprintln!("Active on workspaces: {}", config.workspaces.join(","));
        }
    }

    let ws_file = temp_dir().join("autotiling");
    if !config.workspaces.is_empty() {
        save_string(&config.workspaces.join(","), &ws_file)?;
    } else if ws_file.exists() {
        fs::remove_file(&ws_file).ok();
    }

    let mut event_types = Vec::new();
    for event in &args.events {
        match event.to_lowercase().as_str() {
            "window" => {
                event_types.push(EventType::Window);
                println!("Window subscribed");
            }
            "mode" => {
                event_types.push(EventType::Mode);
                println!("Mode subscribed");
            }
            "workspace" => {
                event_types.push(EventType::Workspace);
                println!("Workspace subscribed");
            }
            "binding" => {
                event_types.push(EventType::Binding);
                println!("Binding subscribed");
            }
            _ => eprintln!("'{}' is not a valid event", event),
        }
    }

    if event_types.is_empty() {
        eprintln!("No valid events specified");
        std::process::exit(1);
    }

    let connection = Connection::new().context("Failed to connect to sway/i3")?;
    let events = connection
        .subscribe(&event_types)
        .context("Failed to subscribe to events")?;

    for event in events {
        let event = event.context("Error receiving event")?;
        match event {
            Event::Window(_) | Event::Mode(_) | Event::Workspace(_) => {
                let mut conn = Connection::new().context("Failed to connect to sway/i3")?;
                if let Err(e) = switch_splitting(&mut conn, &config) {
                    if config.debug {
                        eprintln!("Error: {}", e);
                    }
                }
            }
            _ => {}
        }
    }

    Ok(())
}

/// Core logic for determining and applying split orientation.
///
/// # Arguments
/// * `connection` - Active i3/sway IPC connection
/// * `config` - Runtime configuration
///
/// # Returns
/// * `Ok(())` if split was applied or skipped appropriately
/// * `Err` if IPC communication failed
fn switch_splitting(connection: &mut Connection, config: &Config) -> Result<()> {
    let tree = connection.get_tree()?;
    let focused = find_focused(&tree).context("No focused container found")?;

    if !config.outputs.is_empty() {
        if let Some(output_name) = &output_name(focused) {
            if !config.outputs.contains(output_name) {
                return Ok(());
            }
        }
    }

    if !config.workspaces.is_empty() {
        if let Some(workspace) = get_workspace(&tree, focused.id) {
            let workspace_num = workspace
                .name
                .as_ref()
                .and_then(|n| n.split_whitespace().next())
                .unwrap_or("");

            if !config.workspaces.contains(&workspace_num.to_string()) {
                return Ok(());
            }
        }
    }

    let is_floating = focused.node_type == NodeType::FloatingCon
        || focused.floating_nodes.iter().any(|n| n.id == focused.id);

    if config.depth_limit > 0 && depth_limit_reached(&tree, focused.id, config.depth_limit) {
        if config.debug {
            eprintln!("Depth limit reached");
        }
        return Ok(());
    }

    let is_full_screen = focused.fullscreen_mode.unwrap_or(0) == 1;
    let parent_layout = get_parent(&tree, focused.id)
        .map(|p| p.layout)
        .unwrap_or(NodeLayout::SplitH);

    let is_stacked = parent_layout == NodeLayout::Stacked;
    let is_tabbed = parent_layout == NodeLayout::Tabbed;

    if is_floating || is_stacked || is_tabbed || is_full_screen {
        return Ok(());
    }

    let rect = &focused.rect;
    let new_layout = if rect.height as f64 > (rect.width as f64 / config.splitratio) {
        "splitv"
    } else {
        "splith"
    };

    let current_layout = match parent_layout {
        NodeLayout::SplitH => "splith",
        NodeLayout::SplitV => "splitv",
        _ => return Ok(()),
    };

    if new_layout != current_layout {
        connection.run_command(new_layout)?;
        if config.debug {
            eprintln!("Switched to {}", new_layout);
        }
    }

    if let Some(percent) = focused.percent {
        if parent_layout == NodeLayout::SplitV && config.splitheight != 1.0 {
            let height_ppt = (percent * config.splitheight * 100.0) as i32;
            connection.run_command(format!("resize set height {} ppt", height_ppt))?;
        } else if parent_layout == NodeLayout::SplitH && config.splitwidth != 1.0 {
            let width_ppt = (percent * config.splitwidth * 100.0) as i32;
            connection.run_command(format!("resize set width {} ppt", width_ppt))?;
        }
    }

    Ok(())
}

/// Recursively finds the currently focused node in the tree.
///
/// # Returns
/// * `Some(&Node)` if a focused node exists
/// * `None` if no node is focused
fn find_focused(node: &Node) -> Option<&Node> {
    if node.focused {
        return Some(node);
    }

    for child in &node.nodes {
        if let Some(found) = find_focused(child) {
            return Some(found);
        }
    }

    for child in &node.floating_nodes {
        if let Some(found) = find_focused(child) {
            return Some(found);
        }
    }

    None
}

/// Extracts output name from node if available.
fn output_name(node: &Node) -> Option<String> {
    if node.node_type == NodeType::Output {
        return node.name.clone();
    }
    None
}

/// Finds the workspace containing the target node.
///
/// # Arguments
/// * `tree` - Root node of the tree
/// * `focused_id` - ID of the target node
///
/// # Returns
/// * `Some(&Node)` if workspace is found
/// * `None` otherwise
fn get_workspace<'a>(tree: &'a Node, focused_id: i64) -> Option<&'a Node> {
    fn find_workspace_for_id<'a>(node: &'a Node, target_id: i64) -> Option<&'a Node> {
        for child in &node.nodes {
            if find_in_tree(child, target_id).is_some() {
                if node.node_type == NodeType::Workspace {
                    return Some(node);
                }
            }
        }

        for child in &node.floating_nodes {
            if find_in_tree(child, target_id).is_some() {
                if node.node_type == NodeType::Workspace {
                    return Some(node);
                }
            }
        }

        None
    }

    find_workspace_for_id(tree, focused_id)
}

/// Searches tree for node with target ID.
fn find_in_tree(node: &Node, target_id: i64) -> Option<&Node> {
    if node.id == target_id {
        return Some(node);
    }

    for child in &node.nodes {
        if let Some(found) = find_in_tree(child, target_id) {
            return Some(found);
        }
    }

    for child in &node.floating_nodes {
        if let Some(found) = find_in_tree(child, target_id) {
            return Some(found);
        }
    }

    None
}

/// Finds the parent node of the target.
///
/// # Returns
/// * `Some(&Node)` if parent found
/// * `None` if target is root or not found
fn get_parent<'a>(tree: &'a Node, target_id: i64) -> Option<&'a Node> {
    for child in &tree.nodes {
        if child.id == target_id {
            return Some(tree);
        }
        if let Some(parent) = get_parent(child, target_id) {
            return Some(parent);
        }
    }

    for child in &tree.floating_nodes {
        if child.id == target_id {
            return Some(tree);
        }
        if let Some(parent) = get_parent(child, target_id) {
            return Some(parent);
        }
    }

    None
}

/// Checks if the depth limit has been reached for the focused container.
///
/// Counts split levels from focused node up to workspace. Only containers
/// with multiple children increment the depth counter.
///
/// # Arguments
/// * `tree` - Root node
/// * `focused_id` - ID of focused container
/// * `depth_limit` - Maximum allowed depth
///
/// # Returns
/// * `true` if depth limit reached
/// * `false` if workspace reached before limit
fn depth_limit_reached(tree: &Node, focused_id: i64, depth_limit: usize) -> bool {
    let path = build_path_to_node(tree, focused_id);

    if path.is_empty() {
        return false;
    }

    let mut current_depth = 0;

    for node in path.iter().rev() {
        if node.node_type == NodeType::Workspace {
            return false;
        }

        if node.nodes.len() > 1 {
            current_depth += 1;
            if current_depth >= depth_limit {
                return true;
            }
        }
    }

    false
}

/// Builds path from root to target node.
///
/// # Returns
/// * `Vec<Node>` containing cloned nodes from root to target
/// * Empty vector if node not found
fn build_path_to_node(node: &Node, target_id: i64) -> Vec<Node> {
    if node.id == target_id {
        return vec![node.clone()];
    }

    for child in &node.nodes {
        let mut path = build_path_to_node(child, target_id);
        if !path.is_empty() {
            path.insert(0, node.clone());
            return path;
        }
    }

    for child in &node.floating_nodes {
        let mut path = build_path_to_node(child, target_id);
        if !path.is_empty() {
            path.insert(0, node.clone());
            return path;
        }
    }

    Vec::new()
}

/// Returns temporary directory path.
fn temp_dir() -> PathBuf {
    std::env::var("TMPDIR")
        .or_else(|_| std::env::var("TEMP"))
        .or_else(|_| std::env::var("TMP"))
        .unwrap_or_else(|_| "/tmp".to_string())
        .into()
}

/// Writes string to file.
fn save_string(content: &str, path: &PathBuf) -> Result<()> {
    fs::write(path, content).context("Failed to write file")
}
