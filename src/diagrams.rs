use std::collections::{BTreeMap, HashMap, HashSet};

use egui::{Align2, Color32, Pos2, Rect, Stroke, Ui, pos2, vec2};

use crate::fonts::proportional_font;
use crate::markdown::DiagramKind;
use crate::syntax::escape_html;

// ---------------------------------------------------------------------------
// Pure-Rust TeX / LaTeX Math Typography Formatter
// ---------------------------------------------------------------------------

const TEX_SYMBOLS: &[(&str, &str)] = &[
    ("\\alpha", "α"),
    ("\\beta", "β"),
    ("\\gamma", "γ"),
    ("\\delta", "δ"),
    ("\\epsilon", "ϵ"),
    ("\\varepsilon", "ε"),
    ("\\zeta", "ζ"),
    ("\\eta", "η"),
    ("\\theta", "θ"),
    ("\\iota", "ι"),
    ("\\kappa", "κ"),
    ("\\lambda", "λ"),
    ("\\mu", "μ"),
    ("\\nu", "ν"),
    ("\\xi", "ξ"),
    ("\\pi", "π"),
    ("\\rho", "ρ"),
    ("\\sigma", "σ"),
    ("\\tau", "τ"),
    ("\\upsilon", "υ"),
    ("\\phi", "ϕ"),
    ("\\varphi", "φ"),
    ("\\chi", "χ"),
    ("\\psi", "ψ"),
    ("\\omega", "ω"),
    ("\\Gamma", "Γ"),
    ("\\Delta", "Δ"),
    ("\\Theta", "Θ"),
    ("\\Lambda", "Λ"),
    ("\\Xi", "Ξ"),
    ("\\Pi", "Π"),
    ("\\Sigma", "Σ"),
    ("\\Phi", "Φ"),
    ("\\Psi", "Ψ"),
    ("\\Omega", "Ω"),
    ("\\infty", "∞"),
    ("\\partial", "∂"),
    ("\\nabla", "∇"),
    ("\\sum", "∑"),
    ("\\prod", "∏"),
    ("\\int", "∫"),
    ("\\oint", "∮"),
    ("\\pm", "±"),
    ("\\mp", "∓"),
    ("\\times", "×"),
    ("\\div", "÷"),
    ("\\cdot", "·"),
    ("\\ast", "∗"),
    ("\\star", "⋆"),
    ("\\leq", "≤"),
    ("\\le", "≤"),
    ("\\geq", "≥"),
    ("\\ge", "≥"),
    ("\\neq", "≠"),
    ("\\ne", "≠"),
    ("\\approx", "≈"),
    ("\\equiv", "≡"),
    ("\\sim", "∼"),
    ("\\propto", "∝"),
    ("\\in", "∈"),
    ("\\notin", "∉"),
    ("\\subset", "⊂"),
    ("\\subseteq", "⊆"),
    ("\\supset", "⊃"),
    ("\\supseteq", "⊇"),
    ("\\cup", "∪"),
    ("\\cap", "∩"),
    ("\\emptyset", "∅"),
    ("\\forall", "∀"),
    ("\\exists", "∃"),
    ("\\neg", "¬"),
    ("\\land", "∧"),
    ("\\lor", "∨"),
    ("\\Rightarrow", "⇒"),
    ("\\Leftarrow", "⇐"),
    ("\\Leftrightarrow", "⇔"),
    ("\\rightarrow", "→"),
    ("\\to", "→"),
    ("\\leftarrow", "←"),
    ("\\leftrightarrow", "↔"),
    ("\\mapsto", "↦"),
    ("\\ldots", "…"),
    ("\\cdots", "⋯"),
    ("\\quad", "  "),
    ("\\qquad", "    "),
    ("\\,", " "),
    ("\\;", " "),
    ("\\left", ""),
    ("\\right", ""),
];

/// Convert TeX/LaTeX math notation into clean Unicode mathematical typography for
/// offline native GPU preview and PDF rendering.
pub fn format_tex_math(tex: &str) -> String {
    let mut s = tex.trim().to_string();

    // Expand matrices `\begin{pmatrix} a & b \\ c & d \end{pmatrix}`
    for env in ["pmatrix", "bmatrix", "matrix", "vmatrix"] {
        let open_tag = format!("\\begin{{{env}}}");
        let close_tag = format!("\\end{{{env}}}");
        while let Some(start) = s.find(&open_tag) {
            let after = &s[start + open_tag.len()..];
            let Some(end) = after.find(&close_tag) else {
                break;
            };
            let body = &after[..end];
            let (l_br, r_br) = match env {
                "pmatrix" => ("(", ")"),
                "bmatrix" => ("[", "]"),
                "vmatrix" => ("|", "|"),
                _ => ("", ""),
            };
            let rows: Vec<String> = body
                .split("\\\\")
                .map(|r| {
                    let cols: Vec<&str> = r.split('&').map(str::trim).collect();
                    format!("{l_br} {} {r_br}", cols.join("  "))
                })
                .collect();
            let formatted = rows.join("\n");
            let total_end = start + open_tag.len() + end + close_tag.len();
            s.replace_range(start..total_end, &formatted);
        }
    }

    // Expand `\frac{num}{den}` -> `(num)/(den)` and `\sqrt{x}` -> `√(x)`
    s = expand_two_arg_command(&s, "\\frac", |a, b| {
        let na = if a.len() > 1 { format!("({a})") } else { a.to_string() };
        let nb = if b.len() > 1 { format!("({b})") } else { b.to_string() };
        format!("{na}/{nb}")
    });
    s = expand_one_arg_command(&s, "\\sqrt", |a| format!("√({a})"));
    s = expand_one_arg_command(&s, "\\text", |a| a.to_string());
    s = expand_one_arg_command(&s, "\\mathrm", |a| a.to_string());
    s = expand_one_arg_command(&s, "\\mathbf", |a| a.to_string());
    s = expand_one_arg_command(&s, "\\mathbb", |a| match a {
        "R" => "ℝ".to_string(),
        "N" => "ℕ".to_string(),
        "Z" => "ℤ".to_string(),
        "Q" => "ℚ".to_string(),
        "C" => "ℂ".to_string(),
        other => other.to_string(),
    });

    // Replace longer TeX symbol commands first so `\varepsilon` beats `\var`
    let mut sorted_syms = TEX_SYMBOLS.to_vec();
    sorted_syms.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    for (cmd, glyph) in sorted_syms {
        s = replace_tex_command(&s, cmd, glyph);
    }

    // Convert superscripts `^{...}` / `^x` and subscripts `_{...}` / `_x`
    s = apply_super_and_subscripts(&s);
    s.replace('{', "").replace('}', "")
}

fn replace_tex_command(input: &str, cmd: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    let cmd_is_alpha = cmd.chars().skip(1).all(|c| c.is_ascii_alphabetic());
    while let Some(pos) = rest.find(cmd) {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + cmd.len()..];
        if cmd_is_alpha && after.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
            out.push_str(cmd);
            rest = after;
        } else {
            out.push_str(replacement);
            rest = after.strip_prefix(' ').unwrap_or(after);
        }
    }
    out.push_str(rest);
    out
}

fn extract_braced_arg(s: &str) -> Option<(&str, &str)> {
    let trimmed = s.trim_start();
    if !trimmed.starts_with('{') {
        return None;
    }
    let mut depth = 0usize;
    for (idx, ch) in trimmed.char_indices() {
        if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
            if depth == 0 {
                return Some((&trimmed[1..idx], &trimmed[idx + 1..]));
            }
        }
    }
    None
}

fn expand_one_arg_command<F>(input: &str, cmd: &str, f: F) -> String
where
    F: Fn(&str) -> String,
{
    let mut s = input.to_string();
    while let Some(pos) = s.find(cmd) {
        let after = &s[pos + cmd.len()..];
        let Some((arg, tail)) = extract_braced_arg(after) else {
            break;
        };
        let consumed = s.len() - tail.len();
        let rep = f(arg);
        s.replace_range(pos..consumed, &rep);
    }
    s
}

fn expand_two_arg_command<F>(input: &str, cmd: &str, f: F) -> String
where
    F: Fn(&str, &str) -> String,
{
    let mut s = input.to_string();
    while let Some(pos) = s.find(cmd) {
        let after = &s[pos + cmd.len()..];
        let Some((arg1, tail1)) = extract_braced_arg(after) else {
            break;
        };
        let Some((arg2, tail2)) = extract_braced_arg(tail1) else {
            break;
        };
        let consumed = s.len() - tail2.len();
        let rep = f(arg1, arg2);
        s.replace_range(pos..consumed, &rep);
    }
    s
}

fn apply_super_and_subscripts(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if (chars[i] == '^' || chars[i] == '_') && i + 1 < chars.len() {
            let is_sup = chars[i] == '^';
            i += 1;
            let mut group = String::new();
            if chars[i] == '{' {
                i += 1;
                let mut depth = 1;
                while i < chars.len() && depth > 0 {
                    if chars[i] == '{' {
                        depth += 1;
                    } else if chars[i] == '}' {
                        depth -= 1;
                        if depth == 0 {
                            i += 1;
                            break;
                        }
                    }
                    group.push(chars[i]);
                    i += 1;
                }
            } else {
                group.push(chars[i]);
                i += 1;
            }
            let mapped: Option<String> = group
                .chars()
                .map(|c| if is_sup { to_superscript_char(c) } else { to_subscript_char(c) })
                .collect();
            if let Some(m) = mapped {
                out.push_str(&m);
            } else {
                out.push(if is_sup { '^' } else { '_' });
                if group.chars().count() > 1 {
                    out.push('(');
                    out.push_str(&group);
                    out.push(')');
                } else {
                    out.push_str(&group);
                }
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn to_superscript_char(c: char) -> Option<char> {
    Some(match c {
        '0' => '⁰',
        '1' => '¹',
        '2' => '²',
        '3' => '³',
        '4' => '⁴',
        '5' => '⁵',
        '6' => '⁶',
        '7' => '⁷',
        '8' => '⁸',
        '9' => '⁹',
        '+' => '⁺',
        '-' => '⁻',
        '=' => '⁼',
        '(' => '⁽',
        ')' => '⁾',
        'n' => 'ⁿ',
        'i' => 'ⁱ',
        'T' => 'ᵀ',
        'x' => 'ˣ',
        'y' => 'ʸ',
        _ => return None,
    })
}

fn to_subscript_char(c: char) -> Option<char> {
    Some(match c {
        '0' => '₀',
        '1' => '₁',
        '2' => '₂',
        '3' => '₃',
        '4' => '₄',
        '5' => '₅',
        '6' => '₆',
        '7' => '₇',
        '8' => '₈',
        '9' => '₉',
        '+' => '₊',
        '-' => '₋',
        '=' => '₌',
        '(' => '₍',
        ')' => '₎',
        'a' => 'ₐ',
        'e' => 'ₑ',
        'i' => 'ᵢ',
        'j' => 'ⱼ',
        'k' => 'ₖ',
        'n' => 'ₙ',
        'o' => 'ₒ',
        'p' => 'ₚ',
        'r' => 'ᵣ',
        's' => 'ₛ',
        't' => 'ₜ',
        'u' => 'ᵤ',
        'v' => 'ᵥ',
        'x' => 'ₓ',
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// Pure-Rust Mermaid & Graphviz DOT -> SVG Renderer
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfNodeShape {
    Rect,
    Rounded,
    Diamond,
    Circle,
}

#[derive(Debug, Clone)]
pub struct PdfDiagramNode {
    pub id: String,
    pub label: String,
    pub rect_center_mm: (f32, f32),
    pub size_mm: (f32, f32),
    pub shape: PdfNodeShape,
}

#[derive(Debug, Clone)]
pub struct PdfDiagramEdge {
    pub start_mm: (f32, f32),
    pub end_mm: (f32, f32),
    pub label: String,
    pub directed: bool,
    pub dashed: bool,
}

#[derive(Debug, Clone)]
pub struct PdfDiagramLayout {
    pub width_mm: f32,
    pub height_mm: f32,
    pub nodes: Vec<PdfDiagramNode>,
    pub edges: Vec<PdfDiagramEdge>,
    pub lifelines_mm: Vec<(f32, f32, f32)>, // (x, y_top, y_bottom) for sequence diagrams
}

/// Compute a publication-ready vector layout (in millimeters, scaled to fit `max_width_mm`)
/// for Mermaid flowcharts, sequence diagrams, and Graphviz DOT graphs so `pdf.rs` can draw
/// true vector shapes, arrows, and labels directly into exported PDFs.
pub fn layout_diagram_for_pdf(
    kind: DiagramKind,
    source: &str,
    max_width_mm: f32,
) -> PdfDiagramLayout {
    let trimmed = source.trim();
    if kind == DiagramKind::Mermaid && trimmed.starts_with("sequenceDiagram") {
        return layout_sequence_for_pdf(trimmed, max_width_mm);
    }
    let graph = match kind {
        DiagramKind::Mermaid => parse_mermaid_flowchart(trimmed),
        DiagramKind::Graphviz => parse_graphviz_dot(trimmed),
    };
    layout_layered_graph_for_pdf(&graph, max_width_mm)
}

fn layout_layered_graph_for_pdf(graph: &ParsedGraph, max_width_mm: f32) -> PdfDiagramLayout {
    if graph.nodes.is_empty() {
        return PdfDiagramLayout {
            width_mm: 60.0,
            height_mm: 14.0,
            nodes: Vec::new(),
            edges: Vec::new(),
            lifelines_mm: Vec::new(),
        };
    }

    let mut in_deg: HashMap<&str, usize> = HashMap::new();
    let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
    for n in &graph.nodes {
        in_deg.insert(&n.id, 0);
    }
    for e in &graph.edges {
        adj.entry(&e.from).or_default().push(&e.to);
        *in_deg.entry(&e.to).or_insert(0) += 1;
    }

    let mut rank: HashMap<&str, usize> = HashMap::new();
    let mut visited: HashSet<&str> = HashSet::new();
    let mut queue: Vec<&str> = graph
        .nodes
        .iter()
        .filter(|n| in_deg.get(n.id.as_str()).copied().unwrap_or(0) == 0)
        .map(|n| n.id.as_str())
        .collect();
    if queue.is_empty() {
        queue.push(graph.nodes[0].id.as_str());
    }
    for &root in &queue {
        rank.insert(root, 0);
    }
    let mut head = 0;
    while head < queue.len() {
        let u = queue[head];
        head += 1;
        visited.insert(u);
        let r_u = rank.get(u).copied().unwrap_or(0);
        if let Some(neighbors) = adj.get(u) {
            for &v in neighbors {
                let next_r = (r_u + 1).min(graph.nodes.len());
                let cur_v = rank.get(v).copied().unwrap_or(0);
                if !rank.contains_key(v) || (!visited.contains(v) && next_r > cur_v) {
                    rank.insert(v, next_r);
                }
                if !visited.contains(v) && !queue.contains(&v) {
                    queue.push(v);
                }
            }
        }
    }
    for n in &graph.nodes {
        rank.entry(&n.id).or_insert(0);
    }

    let mut layers: BTreeMap<usize, Vec<&GraphNode>> = BTreeMap::new();
    for n in &graph.nodes {
        let r = rank.get(n.id.as_str()).copied().unwrap_or(0);
        layers.entry(r).or_default().push(n);
    }

    let num_layers = layers.len().max(1);
    let max_per_layer = layers.values().map(Vec::len).max().unwrap_or(1).max(1);

    let base_w = 34.0_f32;
    let base_h = 10.5_f32;
    let base_gap_p = 17.0_f32;
    let base_gap_s = 7.0_f32;
    let pad = 5.0_f32;

    let (nat_w, nat_h) = if graph.horizontal {
        (
            pad * 2.0 + (num_layers as f32) * base_w + ((num_layers - 1) as f32) * base_gap_p,
            pad * 2.0 + (max_per_layer as f32) * base_h + ((max_per_layer - 1) as f32) * base_gap_s,
        )
    } else {
        (
            pad * 2.0 + (max_per_layer as f32) * base_w + ((max_per_layer - 1) as f32) * base_gap_s,
            pad * 2.0 + (num_layers as f32) * base_h + ((num_layers - 1) as f32) * base_gap_p,
        )
    };

    let scale = if nat_w > max_width_mm {
        (max_width_mm / nat_w).clamp(0.45, 1.0)
    } else {
        1.0
    };
    let nw = base_w * scale;
    let nh = base_h * scale;
    let gp = base_gap_p * scale;
    let gs = base_gap_s * scale;
    let ps = pad * scale;
    let total_w = nat_w * scale;
    let total_h = nat_h * scale;

    let mut centers: HashMap<&str, (f32, f32)> = HashMap::new();
    let mut pdf_nodes = Vec::with_capacity(graph.nodes.len());

    for (layer_idx, (_rk, group)) in layers.iter().enumerate() {
        let count = group.len();
        for (idx_in_layer, node) in group.iter().enumerate() {
            let (cx, cy) = if graph.horizontal {
                let x = ps + (layer_idx as f32) * (nw + gp) + nw * 0.5;
                let th = (count as f32) * nh + ((count - 1) as f32) * gs;
                let sy = (total_h - th) * 0.5;
                let y = sy + (idx_in_layer as f32) * (nh + gs) + nh * 0.5;
                (x, y)
            } else {
                let tw = (count as f32) * nw + ((count - 1) as f32) * gs;
                let sx = (total_w - tw) * 0.5;
                let x = sx + (idx_in_layer as f32) * (nw + gs) + nw * 0.5;
                let y = ps + (layer_idx as f32) * (nh + gp) + nh * 0.5;
                (x, y)
            };
            centers.insert(&node.id, (cx, cy));
            pdf_nodes.push(PdfDiagramNode {
                id: node.id.clone(),
                label: truncate_svg_label(&node.label, 20),
                rect_center_mm: (cx, cy),
                size_mm: (nw, nh),
                shape: match node.shape {
                    NodeShape::Rect => PdfNodeShape::Rect,
                    NodeShape::Rounded => PdfNodeShape::Rounded,
                    NodeShape::Diamond => PdfNodeShape::Diamond,
                    NodeShape::Circle => PdfNodeShape::Circle,
                },
            });
        }
    }

    let mut pdf_edges = Vec::with_capacity(graph.edges.len());
    for e in &graph.edges {
        let (Some(&(x1, y1)), Some(&(x2, y2))) =
            (centers.get(e.from.as_str()), centers.get(e.to.as_str()))
        else {
            continue;
        };
        let (start, end) = if graph.horizontal {
            let dir = if x2 >= x1 { 1.0 } else { -1.0 };
            ((x1 + dir * nw * 0.5, y1), (x2 - dir * nw * 0.5, y2))
        } else {
            let dir = if y2 >= y1 { 1.0 } else { -1.0 };
            ((x1, y1 + dir * nh * 0.5), (x2, y2 - dir * nh * 0.5))
        };
        pdf_edges.push(PdfDiagramEdge {
            start_mm: start,
            end_mm: end,
            label: e.label.clone(),
            directed: e.directed,
            dashed: e.dashed,
        });
    }

    PdfDiagramLayout {
        width_mm: total_w,
        height_mm: total_h,
        nodes: pdf_nodes,
        edges: pdf_edges,
        lifelines_mm: Vec::new(),
    }
}

fn layout_sequence_for_pdf(src: &str, max_width_mm: f32) -> PdfDiagramLayout {
    let mut participants: Vec<(String, String)> = Vec::new();
    let mut messages: Vec<(String, String, String, bool)> = Vec::new();

    let ensure_actor = |id: &str, alias: Option<&str>, list: &mut Vec<(String, String)>| {
        if let Some(existing) = list.iter_mut().find(|(k, _)| k == id) {
            if let Some(a) = alias {
                existing.1 = a.to_string();
            }
        } else {
            list.push((id.to_string(), alias.unwrap_or(id).to_string()));
        }
    };

    for raw in src.lines().skip(1) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }
        if let Some(rest) = line
            .strip_prefix("participant ")
            .or_else(|| line.strip_prefix("actor "))
        {
            if let Some((id, alias)) = rest.split_once(" as ") {
                ensure_actor(id.trim(), Some(alias.trim()), &mut participants);
            } else {
                ensure_actor(rest.trim(), None, &mut participants);
            }
            continue;
        }
        for arrow in ["-->>", "->>", "-->", "->"] {
            if let Some(pos) = line.find(arrow) {
                let from = line[..pos].trim();
                let after = line[pos + arrow.len()..].trim();
                let (to, msg) = after
                    .split_once(':')
                    .map_or((after, ""), |(t, m)| (t.trim(), m.trim()));
                ensure_actor(from, None, &mut participants);
                ensure_actor(to, None, &mut participants);
                messages.push((
                    from.to_string(),
                    to.to_string(),
                    msg.to_string(),
                    arrow.starts_with("--"),
                ));
                break;
            }
        }
    }

    let col_w = 38.0_f32;
    let pad = 5.0_f32;
    let head_h = 9.0_f32;
    let row_h = 11.0_f32;
    let count = participants.len().max(1);
    let nat_w = pad * 2.0 + (count as f32) * col_w;
    let nat_h = pad * 2.0 + head_h + 6.0 + (messages.len().max(1) as f32) * row_h + 4.0;
    let scale = if nat_w > max_width_mm {
        (max_width_mm / nat_w).clamp(0.45, 1.0)
    } else {
        1.0
    };

    let mut actor_x: HashMap<&str, f32> = HashMap::new();
    let mut nodes = Vec::new();
    let mut lifelines = Vec::new();

    for (idx, (id, label)) in participants.iter().enumerate() {
        let cx = (pad + (idx as f32) * col_w + col_w * 0.5) * scale;
        let cy = (pad + head_h * 0.5) * scale;
        actor_x.insert(id.as_str(), cx);
        nodes.push(PdfDiagramNode {
            id: id.clone(),
            label: truncate_svg_label(label, 16),
            rect_center_mm: (cx, cy),
            size_mm: (28.0 * scale, head_h * scale),
            shape: PdfNodeShape::Rounded,
        });
        lifelines.push((cx, (pad + head_h) * scale, (nat_h - pad) * scale));
    }

    let mut edges = Vec::new();
    for (m_idx, (from, to, msg, dashed)) in messages.iter().enumerate() {
        let (Some(&x1), Some(&x2)) = (actor_x.get(from.as_str()), actor_x.get(to.as_str())) else {
            continue;
        };
        let y = (pad + head_h + 7.5 + (m_idx as f32) * row_h) * scale;
        edges.push(PdfDiagramEdge {
            start_mm: (x1, y),
            end_mm: (x2, y),
            label: msg.clone(),
            directed: true,
            dashed: *dashed,
        });
    }

    PdfDiagramLayout {
        width_mm: nat_w * scale,
        height_mm: nat_h * scale,
        nodes,
        edges,
        lifelines_mm: lifelines,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NodeShape {
    Rect,
    Rounded,
    Diamond,
    Circle,
}

#[derive(Debug, Clone)]
struct GraphNode {
    id: String,
    label: String,
    shape: NodeShape,
}

#[derive(Debug, Clone)]
struct GraphEdge {
    from: String,
    to: String,
    label: String,
    directed: bool,
    dashed: bool,
}

#[derive(Debug, Clone)]
struct ParsedGraph {
    horizontal: bool,
    nodes: Vec<GraphNode>,
    edges: Vec<GraphEdge>,
}

/// Render a Mermaid (`flowchart`, `graph`, `sequenceDiagram`) or Graphviz (`digraph`, `graph`)
/// diagram directly onto an `egui::Ui` canvas using crisp native vector shapes and OS fonts.
pub fn paint_diagram_in_ui(
    ui: &mut Ui,
    kind: DiagramKind,
    source: &str,
    dark_mode: bool,
    zoom: f32,
) {
    let trimmed = source.trim();
    if kind == DiagramKind::Mermaid && trimmed.starts_with("sequenceDiagram") {
        paint_sequence_diagram_ui(ui, trimmed, dark_mode, zoom);
        return;
    }

    let graph = match kind {
        DiagramKind::Mermaid => parse_mermaid_flowchart(trimmed),
        DiagramKind::Graphviz => parse_graphviz_dot(trimmed),
    };
    paint_layered_graph_ui(ui, &graph, dark_mode, zoom);
}

/// Render a Mermaid (`flowchart`, `graph`, `sequenceDiagram`) or Graphviz (`digraph`, `graph`)
/// diagram source string directly to a crisp standalone `<svg>` document in pure Rust.
pub fn render_diagram_to_svg(kind: DiagramKind, source: &str, dark_mode: bool) -> String {
    let trimmed = source.trim();
    if kind == DiagramKind::Mermaid && trimmed.starts_with("sequenceDiagram") {
        return render_sequence_diagram_svg(trimmed, dark_mode);
    }

    let graph = match kind {
        DiagramKind::Mermaid => parse_mermaid_flowchart(trimmed),
        DiagramKind::Graphviz => parse_graphviz_dot(trimmed),
    };

    render_layered_graph_svg(&graph, dark_mode)
}

fn parse_mermaid_flowchart(src: &str) -> ParsedGraph {
    let mut horizontal = false;
    let mut node_map: HashMap<String, GraphNode> = HashMap::new();
    let mut node_order: Vec<String> = Vec::new();
    let mut edges = Vec::new();

    for raw_line in src.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("flowchart ") || lower.starts_with("graph ") {
            if lower.contains(" lr") || lower.contains(" rl") {
                horizontal = true;
            }
            continue;
        }
        if lower.starts_with("subgraph") || lower == "end" || lower.starts_with("style ") || lower.starts_with("classdef ") {
            continue;
        }

        for stmt in line.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            if let Some((lhs, arrow, edge_label, rhs)) = split_mermaid_edge(stmt) {
                let n1 = register_mermaid_node(lhs, &mut node_map, &mut node_order);
                let n2 = register_mermaid_node(rhs, &mut node_map, &mut node_order);
                edges.push(GraphEdge {
                    from: n1,
                    to: n2,
                    label: edge_label,
                    directed: arrow.contains('>'),
                    dashed: arrow.contains('.'),
                });
            } else {
                register_mermaid_node(stmt, &mut node_map, &mut node_order);
            }
        }
    }

    let nodes = node_order
        .into_iter()
        .filter_map(|id| node_map.remove(&id))
        .collect();
    ParsedGraph {
        horizontal,
        nodes,
        edges,
    }
}

fn split_mermaid_edge(stmt: &str) -> Option<(&str, &str, String, &str)> {
    for arrow in ["-.->", "==>", "-->", "---", "-.-", "->"] {
        if let Some(pos) = stmt.find(arrow) {
            let lhs = stmt[..pos].trim();
            let mut rhs = stmt[pos + arrow.len()..].trim();
            let mut label = String::new();
            if let Some(after_pipe) = rhs.strip_prefix('|')
                && let Some(end_pipe) = after_pipe.find('|')
            {
                label = after_pipe[..end_pipe].trim().to_string();
                rhs = after_pipe[end_pipe + 1..].trim();
            }
            if !lhs.is_empty() && !rhs.is_empty() {
                return Some((lhs, arrow, label, rhs));
            }
        }
    }
    None
}

fn register_mermaid_node(
    raw: &str,
    map: &mut HashMap<String, GraphNode>,
    order: &mut Vec<String>,
) -> String {
    let s = raw.trim();
    let (id, label, shape) = if let Some(p) = s.find("((")
        && let Some(e) = s.rfind("))")
        && e > p + 2
    {
        (s[..p].trim(), clean_label(&s[p + 2..e]), NodeShape::Circle)
    } else if let Some(p) = s.find("([")
        && let Some(e) = s.rfind("])")
        && e > p + 2
    {
        (s[..p].trim(), clean_label(&s[p + 2..e]), NodeShape::Rounded)
    } else if let Some(p) = s.find('[')
        && let Some(e) = s.rfind(']')
        && e > p + 1
    {
        (s[..p].trim(), clean_label(&s[p + 1..e]), NodeShape::Rect)
    } else if let Some(p) = s.find('{')
        && let Some(e) = s.rfind('}')
        && e > p + 1
    {
        (s[..p].trim(), clean_label(&s[p + 1..e]), NodeShape::Diamond)
    } else if let Some(p) = s.find('(')
        && let Some(e) = s.rfind(')')
        && e > p + 1
    {
        (s[..p].trim(), clean_label(&s[p + 1..e]), NodeShape::Rounded)
    } else {
        (s, clean_label(s), NodeShape::Rounded)
    };

    let id_str = id.to_string();
    if !map.contains_key(&id_str) {
        order.push(id_str.clone());
        map.insert(
            id_str.clone(),
            GraphNode {
                id: id_str.clone(),
                label,
                shape,
            },
        );
    } else if raw.contains(['[', '(', '{'])
        && let Some(existing) = map.get_mut(&id_str)
    {
        existing.label = label;
        existing.shape = shape;
    }
    id_str
}

fn parse_graphviz_dot(src: &str) -> ParsedGraph {
    let mut horizontal = false;
    let mut node_map: HashMap<String, GraphNode> = HashMap::new();
    let mut node_order: Vec<String> = Vec::new();
    let mut edges = Vec::new();

    // Strip `{` header and trailing `}`
    let body = if let Some(open) = src.find('{') {
        let end = src.rfind('}').unwrap_or(src.len());
        &src[open + 1..end]
    } else {
        src
    };

    for raw_stmt in body.split([';', '\n']) {
        let stmt = raw_stmt.trim();
        if stmt.is_empty() || stmt.starts_with("//") || stmt.starts_with('#') {
            continue;
        }
        if stmt.replace(' ', "").eq_ignore_ascii_case("rankdir=lr")
            || stmt.contains("rankdir=\"LR\"")
            || stmt.contains("rankdir=LR")
        {
            horizontal = true;
            continue;
        }
        if stmt.starts_with("node ") || stmt.starts_with("edge ") || stmt.starts_with("graph ") {
            continue;
        }

        let (core, attrs) = if let Some(attr_start) = stmt.find('[')
            && let Some(attr_end) = stmt.rfind(']')
            && attr_end > attr_start
        {
            (&stmt[..attr_start].trim(), &stmt[attr_start + 1..attr_end])
        } else {
            (&stmt, "")
        };

        let attr_label = extract_dot_attr(attrs, "label");
        let attr_shape = match extract_dot_attr(attrs, "shape").as_deref() {
            Some("box" | "rect" | "rectangle") => NodeShape::Rect,
            Some("diamond") => NodeShape::Diamond,
            Some("circle" | "doublecircle") => NodeShape::Circle,
            _ => NodeShape::Rounded,
        };

        if core.contains("->") || core.contains("--") {
            let directed = core.contains("->");
            let sep = if directed { "->" } else { "--" };
            let parts: Vec<&str> = core.split(sep).map(str::trim).filter(|p| !p.is_empty()).collect();
            for pair in parts.windows(2) {
                let from = clean_label(pair[0]);
                let to = clean_label(pair[1]);
                ensure_dot_node(&from, None, NodeShape::Rounded, &mut node_map, &mut node_order);
                ensure_dot_node(&to, None, NodeShape::Rounded, &mut node_map, &mut node_order);
                edges.push(GraphEdge {
                    from,
                    to,
                    label: attr_label.clone().unwrap_or_default(),
                    directed,
                    dashed: extract_dot_attr(attrs, "style").as_deref() == Some("dashed"),
                });
            }
        } else if !core.contains('=') {
            let id = clean_label(core);
            if !id.is_empty() && id != "}" && id != "{" {
                ensure_dot_node(&id, attr_label, attr_shape, &mut node_map, &mut node_order);
            }
        }
    }

    let nodes = node_order
        .into_iter()
        .filter_map(|id| node_map.remove(&id))
        .collect();
    ParsedGraph {
        horizontal,
        nodes,
        edges,
    }
}

fn ensure_dot_node(
    id: &str,
    label: Option<String>,
    shape: NodeShape,
    map: &mut HashMap<String, GraphNode>,
    order: &mut Vec<String>,
) {
    if let Some(existing) = map.get_mut(id) {
        if let Some(lbl) = label {
            existing.label = lbl;
        }
        if shape != NodeShape::Rounded {
            existing.shape = shape;
        }
    } else {
        order.push(id.to_string());
        map.insert(
            id.to_string(),
            GraphNode {
                id: id.to_string(),
                label: label.unwrap_or_else(|| id.to_string()),
                shape,
            },
        );
    }
}

fn extract_dot_attr(attrs: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=");
    let pos = attrs.find(&needle)?;
    let rest = attrs[pos + needle.len()..].trim_start();
    if let Some(quoted) = rest.strip_prefix('"') {
        let end = quoted.find('"')?;
        Some(quoted[..end].to_string())
    } else {
        let token: String = rest
            .chars()
            .take_while(|c| !c.is_whitespace() && *c != ',' && *c != ';')
            .collect();
        Some(token)
    }
}

fn clean_label(raw: &str) -> String {
    raw.trim()
        .trim_matches('"')
        .trim_matches('\'')
        .to_string()
}

fn render_layered_graph_svg(graph: &ParsedGraph, dark: bool) -> String {
    let bg = if dark { "#1e222a" } else { "#f8fafc" };
    let node_fill = if dark { "#2c3340" } else { "#ffffff" };
    let node_stroke = if dark { "#60a5fa" } else { "#2563eb" };
    let text_color = if dark { "#f1f5f9" } else { "#0f172a" };
    let edge_color = if dark { "#94a3b8" } else { "#475569" };

    if graph.nodes.is_empty() {
        return format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"360\" height=\"70\" viewBox=\"0 0 360 70\">\
             <rect width=\"360\" height=\"70\" rx=\"8\" fill=\"{bg}\" stroke=\"{edge_color}\"/>\
             <text x=\"180\" y=\"40\" text-anchor=\"middle\" fill=\"{text_color}\" font-family=\"sans-serif\" font-size=\"13\">Empty diagram</text>\
             </svg>"
        );
    }

    // Assign topological layers via longest-path BFS (cycle-safe)
    let mut in_deg: HashMap<&str, usize> = HashMap::new();
    let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
    for n in &graph.nodes {
        in_deg.insert(&n.id, 0);
    }
    for e in &graph.edges {
        adj.entry(&e.from).or_default().push(&e.to);
        *in_deg.entry(&e.to).or_insert(0) += 1;
    }

    let mut rank: HashMap<&str, usize> = HashMap::new();
    let mut visited: HashSet<&str> = HashSet::new();
    let mut queue: Vec<&str> = graph
        .nodes
        .iter()
        .filter(|n| in_deg.get(n.id.as_str()).copied().unwrap_or(0) == 0)
        .map(|n| n.id.as_str())
        .collect();
    if queue.is_empty() {
        queue.push(graph.nodes[0].id.as_str());
    }

    for &root in &queue {
        rank.insert(root, 0);
    }
    let mut head = 0;
    while head < queue.len() {
        let u = queue[head];
        head += 1;
        visited.insert(u);
        let r_u = rank.get(u).copied().unwrap_or(0);
        if let Some(neighbors) = adj.get(u) {
            for &v in neighbors {
                let next_r = (r_u + 1).min(graph.nodes.len());
                let cur_v = rank.get(v).copied().unwrap_or(0);
                if !rank.contains_key(v) || ( !visited.contains(v) && next_r > cur_v ) {
                    rank.insert(v, next_r);
                }
                if !visited.contains(v) && !queue.contains(&v) {
                    queue.push(v);
                }
            }
        }
    }
    for n in &graph.nodes {
        rank.entry(&n.id).or_insert(0);
    }

    let mut layers: BTreeMap<usize, Vec<&GraphNode>> = BTreeMap::new();
    for n in &graph.nodes {
        let r = rank.get(n.id.as_str()).copied().unwrap_or(0);
        layers.entry(r).or_default().push(n);
    }

    let node_w = 148.0_f32;
    let node_h = 46.0_f32;
    let gap_primary = 84.0_f32;
    let gap_secondary = 32.0_f32;
    let pad = 28.0_f32;

    let num_layers = layers.len().max(1);
    let max_per_layer = layers.values().map(Vec::len).max().unwrap_or(1).max(1);

    let (svg_w, svg_h) = if graph.horizontal {
        (
            pad * 2.0 + (num_layers as f32) * node_w + ((num_layers - 1) as f32) * gap_primary,
            pad * 2.0 + (max_per_layer as f32) * node_h + ((max_per_layer - 1) as f32) * gap_secondary,
        )
    } else {
        (
            pad * 2.0 + (max_per_layer as f32) * node_w + ((max_per_layer - 1) as f32) * gap_secondary,
            pad * 2.0 + (num_layers as f32) * node_h + ((num_layers - 1) as f32) * gap_primary,
        )
    };

    let mut centers: HashMap<&str, (f32, f32)> = HashMap::new();
    for (layer_idx, (_rank_key, group)) in layers.iter().enumerate() {
        let count = group.len();
        for (idx_in_layer, node) in group.iter().enumerate() {
            let (cx, cy) = if graph.horizontal {
                let x = pad + (layer_idx as f32) * (node_w + gap_primary) + node_w * 0.5;
                let total_h = (count as f32) * node_h + ((count - 1) as f32) * gap_secondary;
                let start_y = (svg_h - total_h) * 0.5;
                let y = start_y + (idx_in_layer as f32) * (node_h + gap_secondary) + node_h * 0.5;
                (x, y)
            } else {
                let total_w = (count as f32) * node_w + ((count - 1) as f32) * gap_secondary;
                let start_x = (svg_w - total_w) * 0.5;
                let x = start_x + (idx_in_layer as f32) * (node_w + gap_secondary) + node_w * 0.5;
                let y = pad + (layer_idx as f32) * (node_h + gap_primary) + node_h * 0.5;
                (x, y)
            };
            centers.insert(&node.id, (cx, cy));
        }
    }

    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"0 0 {w:.0} {h:.0}\">\n\
         <defs>\
           <marker id=\"arrow\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"7\" markerHeight=\"7\" orient=\"auto-start-reverse\">\
             <path d=\"M 0 1 L 10 5 L 0 9 z\" fill=\"{edge_color}\"/>\
           </marker>\
         </defs>\n\
         <rect width=\"{w:.0}\" height=\"{h:.0}\" rx=\"10\" fill=\"{bg}\"/>\n",
        w = svg_w,
        h = svg_h
    );

    // Draw edges
    for e in &graph.edges {
        let Some(&(x1, y1)) = centers.get(e.from.as_str()) else {
            continue;
        };
        let Some(&(x2, y2)) = centers.get(e.to.as_str()) else {
            continue;
        };
        let (sx, sy, tx, ty) = if graph.horizontal {
            let dir = if x2 >= x1 { 1.0 } else { -1.0 };
            (x1 + dir * node_w * 0.5, y1, x2 - dir * node_w * 0.5, y2)
        } else {
            let dir = if y2 >= y1 { 1.0 } else { -1.0 };
            (x1, y1 + dir * node_h * 0.5, x2, y2 - dir * node_h * 0.5)
        };
        let dash = if e.dashed { " stroke-dasharray=\"5,4\"" } else { "" };
        let marker = if e.directed { " marker-end=\"url(#arrow)\"" } else { "" };
        let mx = (sx + tx) * 0.5;
        let my = (sy + ty) * 0.5;
        svg.push_str(&format!(
            "<line x1=\"{sx:.1}\" y1=\"{sy:.1}\" x2=\"{tx:.1}\" y2=\"{ty:.1}\" stroke=\"{edge_color}\" stroke-width=\"1.8\"{dash}{marker}/>\n"
        ));
        if !e.label.is_empty() {
            svg.push_str(&format!(
                "<text x=\"{mx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"{text_color}\" font-family=\"sans-serif\" font-size=\"11\">{}</text>\n",
                my - 6.0,
                escape_html(&e.label)
            ));
        }
    }

    // Draw nodes
    for node in &graph.nodes {
        let Some(&(cx, cy)) = centers.get(node.id.as_str()) else {
            continue;
        };
        let x = cx - node_w * 0.5;
        let y = cy - node_h * 0.5;
        match node.shape {
            NodeShape::Rect => {
                svg.push_str(&format!(
                    "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{node_w:.1}\" height=\"{node_h:.1}\" rx=\"3\" fill=\"{node_fill}\" stroke=\"{node_stroke}\" stroke-width=\"1.8\"/>\n"
                ));
            }
            NodeShape::Rounded => {
                svg.push_str(&format!(
                    "<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{node_w:.1}\" height=\"{node_h:.1}\" rx=\"14\" fill=\"{node_fill}\" stroke=\"{node_stroke}\" stroke-width=\"1.8\"/>\n"
                ));
            }
            NodeShape::Circle => {
                let r = node_h * 0.55;
                svg.push_str(&format!(
                    "<circle cx=\"{cx:.1}\" cy=\"{cy:.1}\" r=\"{r:.1}\" fill=\"{node_fill}\" stroke=\"{node_stroke}\" stroke-width=\"1.8\"/>\n"
                ));
            }
            NodeShape::Diamond => {
                let hw = node_w * 0.54;
                let hh = node_h * 0.62;
                svg.push_str(&format!(
                    "<polygon points=\"{cx:.1},{:.1} {:.1},{cy:.1} {cx:.1},{:.1} {:.1},{cy:.1}\" fill=\"{node_fill}\" stroke=\"{node_stroke}\" stroke-width=\"1.8\"/>\n",
                    cy - hh,
                    cx + hw,
                    cy + hh,
                    cx - hw
                ));
            }
        }
        let label = truncate_svg_label(&node.label, 20);
        svg.push_str(&format!(
            "<text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"{text_color}\" font-family=\"sans-serif\" font-size=\"13\" font-weight=\"600\">{}</text>\n",
            cy + 4.5,
            escape_html(&label)
        ));
    }

    svg.push_str("</svg>");
    svg
}

fn render_sequence_diagram_svg(src: &str, dark: bool) -> String {
    let bg = if dark { "#1e222a" } else { "#f8fafc" };
    let box_fill = if dark { "#2c3340" } else { "#ffffff" };
    let box_stroke = if dark { "#60a5fa" } else { "#2563eb" };
    let text_color = if dark { "#f1f5f9" } else { "#0f172a" };
    let line_color = if dark { "#94a3b8" } else { "#475569" };

    let mut participants: Vec<(String, String)> = Vec::new();
    let mut messages: Vec<(String, String, String, bool)> = Vec::new();

    let ensure_actor = |id: &str, alias: Option<&str>, list: &mut Vec<(String, String)>| {
        if let Some(existing) = list.iter_mut().find(|(k, _)| k == id) {
            if let Some(a) = alias {
                existing.1 = a.to_string();
            }
        } else {
            list.push((id.to_string(), alias.unwrap_or(id).to_string()));
        }
    };

    for raw in src.lines().skip(1) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }
        if let Some(rest) = line
            .strip_prefix("participant ")
            .or_else(|| line.strip_prefix("actor "))
        {
            if let Some((id, alias)) = rest.split_once(" as ") {
                ensure_actor(id.trim(), Some(alias.trim()), &mut participants);
            } else {
                ensure_actor(rest.trim(), None, &mut participants);
            }
            continue;
        }
        for arrow in ["-->>", "->>", "-->", "->"] {
            if let Some(pos) = line.find(arrow) {
                let from = line[..pos].trim();
                let after = line[pos + arrow.len()..].trim();
                let (to, msg) = after
                    .split_once(':')
                    .map_or((after, ""), |(t, m)| (t.trim(), m.trim()));
                ensure_actor(from, None, &mut participants);
                ensure_actor(to, None, &mut participants);
                messages.push((
                    from.to_string(),
                    to.to_string(),
                    msg.to_string(),
                    arrow.starts_with("--"),
                ));
                break;
            }
        }
    }

    let col_w = 165.0_f32;
    let pad = 28.0_f32;
    let head_h = 38.0_f32;
    let row_h = 46.0_f32;
    let count = participants.len().max(1);
    let svg_w = pad * 2.0 + (count as f32) * col_w;
    let svg_h = pad * 2.0 + head_h + 24.0 + (messages.len().max(1) as f32) * row_h + 24.0;

    let mut actor_x: HashMap<&str, f32> = HashMap::new();
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{svg_w:.0}\" height=\"{svg_h:.0}\" viewBox=\"0 0 {svg_w:.0} {svg_h:.0}\">\n\
         <defs><marker id=\"seqarrow\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"7\" markerHeight=\"7\" orient=\"auto-start-reverse\"><path d=\"M 0 1 L 10 5 L 0 9 z\" fill=\"{line_color}\"/></marker></defs>\n\
         <rect width=\"{svg_w:.0}\" height=\"{svg_h:.0}\" rx=\"10\" fill=\"{bg}\"/>\n"
    );

    for (idx, (id, label)) in participants.iter().enumerate() {
        let cx = pad + (idx as f32) * col_w + col_w * 0.5;
        actor_x.insert(id.as_str(), cx);
        let bx = cx - 58.0;
        let lifeline_top = pad + head_h;
        let lifeline_bottom = svg_h - pad;
        svg.push_str(&format!(
            "<line x1=\"{cx:.1}\" y1=\"{lifeline_top:.1}\" x2=\"{cx:.1}\" y2=\"{lifeline_bottom:.1}\" stroke=\"{line_color}\" stroke-dasharray=\"4,4\"/>\n\
             <rect x=\"{bx:.1}\" y=\"{pad:.1}\" width=\"116\" height=\"{head_h:.1}\" rx=\"6\" fill=\"{box_fill}\" stroke=\"{box_stroke}\" stroke-width=\"1.8\"/>\n\
             <text x=\"{cx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"{text_color}\" font-family=\"sans-serif\" font-size=\"13\" font-weight=\"600\">{}</text>\n",
            pad + 24.0,
            escape_html(&truncate_svg_label(label, 16))
        ));
    }

    for (m_idx, (from, to, msg, dashed)) in messages.iter().enumerate() {
        let Some(&x1) = actor_x.get(from.as_str()) else {
            continue;
        };
        let Some(&x2) = actor_x.get(to.as_str()) else {
            continue;
        };
        let y = pad + head_h + 32.0 + (m_idx as f32) * row_h;
        let dash = if *dashed { " stroke-dasharray=\"5,4\"" } else { "" };
        let mx = (x1 + x2) * 0.5;
        svg.push_str(&format!(
            "<line x1=\"{x1:.1}\" y1=\"{y:.1}\" x2=\"{x2:.1}\" y2=\"{y:.1}\" stroke=\"{line_color}\" stroke-width=\"1.8\"{dash} marker-end=\"url(#seqarrow)\"/>\n\
             <text x=\"{mx:.1}\" y=\"{:.1}\" text-anchor=\"middle\" fill=\"{text_color}\" font-family=\"sans-serif\" font-size=\"12\">{}</text>\n",
            y - 7.0,
            escape_html(msg)
        ));
    }

    svg.push_str("</svg>");
    svg
}

fn truncate_svg_label(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

// ---------------------------------------------------------------------------
// Native GPU `egui::Painter` Vector Diagram Renderer (Infinite-DPI + OS Fonts)
// ---------------------------------------------------------------------------

fn paint_layered_graph_ui(ui: &mut Ui, graph: &ParsedGraph, dark: bool, zoom: f32) {
    let bg = if dark {
        Color32::from_rgb(0x1b, 0x1f, 0x27)
    } else {
        Color32::from_rgb(0xf8, 0xfa, 0xfc)
    };
    let node_fill = if dark {
        Color32::from_rgb(0x28, 0x2f, 0x3d)
    } else {
        Color32::WHITE
    };
    let node_stroke = if dark {
        Color32::from_rgb(0x60, 0xa5, 0xfa)
    } else {
        Color32::from_rgb(0x25, 0x63, 0xeb)
    };
    let text_color = if dark {
        Color32::from_rgb(0xf1, 0xf5, 0xf9)
    } else {
        Color32::from_rgb(0x0f, 0x17, 0x2a)
    };
    let edge_color = if dark {
        Color32::from_rgb(0x94, 0xa3, 0xb8)
    } else {
        Color32::from_rgb(0x64, 0x74, 0x8b)
    };
    let pill_bg = if dark {
        Color32::from_rgb(0x1e, 0x24, 0x30)
    } else {
        Color32::from_rgb(0xe2, 0xe8, 0xf0)
    };

    if graph.nodes.is_empty() {
        ui.label("Empty diagram");
        return;
    }

    // Assign topological ranks
    let mut in_deg: HashMap<&str, usize> = HashMap::new();
    let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
    for n in &graph.nodes {
        in_deg.insert(&n.id, 0);
    }
    for e in &graph.edges {
        adj.entry(&e.from).or_default().push(&e.to);
        *in_deg.entry(&e.to).or_insert(0) += 1;
    }

    let mut rank: HashMap<&str, usize> = HashMap::new();
    let mut visited: HashSet<&str> = HashSet::new();
    let mut queue: Vec<&str> = graph
        .nodes
        .iter()
        .filter(|n| in_deg.get(n.id.as_str()).copied().unwrap_or(0) == 0)
        .map(|n| n.id.as_str())
        .collect();
    if queue.is_empty() {
        queue.push(graph.nodes[0].id.as_str());
    }
    for &root in &queue {
        rank.insert(root, 0);
    }
    let mut head = 0;
    while head < queue.len() {
        let u = queue[head];
        head += 1;
        visited.insert(u);
        let r_u = rank.get(u).copied().unwrap_or(0);
        if let Some(neighbors) = adj.get(u) {
            for &v in neighbors {
                let next_r = (r_u + 1).min(graph.nodes.len());
                let cur_v = rank.get(v).copied().unwrap_or(0);
                if !rank.contains_key(v) || (!visited.contains(v) && next_r > cur_v) {
                    rank.insert(v, next_r);
                }
                if !visited.contains(v) && !queue.contains(&v) {
                    queue.push(v);
                }
            }
        }
    }
    for n in &graph.nodes {
        rank.entry(&n.id).or_insert(0);
    }

    let mut layers: BTreeMap<usize, Vec<&GraphNode>> = BTreeMap::new();
    for n in &graph.nodes {
        let r = rank.get(n.id.as_str()).copied().unwrap_or(0);
        layers.entry(r).or_default().push(n);
    }

    let num_layers = layers.len().max(1);
    let max_per_layer = layers.values().map(Vec::len).max().unwrap_or(1).max(1);

    let natural_node_w = 138.0 * zoom;
    let natural_node_h = 42.0 * zoom;
    let natural_gap_p = 72.0 * zoom;
    let natural_gap_s = 26.0 * zoom;
    let pad = 22.0 * zoom;

    let (nat_w, nat_h) = if graph.horizontal {
        (
            pad * 2.0 + (num_layers as f32) * natural_node_w + ((num_layers - 1) as f32) * natural_gap_p,
            pad * 2.0 + (max_per_layer as f32) * natural_node_h + ((max_per_layer - 1) as f32) * natural_gap_s,
        )
    } else {
        (
            pad * 2.0 + (max_per_layer as f32) * natural_node_w + ((max_per_layer - 1) as f32) * natural_gap_s,
            pad * 2.0 + (num_layers as f32) * natural_node_h + ((num_layers - 1) as f32) * natural_gap_p,
        )
    };

    let avail_w = ui.available_width().max(180.0);
    let fit_scale = if nat_w > avail_w {
        (avail_w / nat_w).clamp(0.55, 1.0)
    } else {
        1.0
    };

    let canvas_w = nat_w * fit_scale;
    let canvas_h = nat_h * fit_scale;
    let node_w = natural_node_w * fit_scale;
    let node_h = natural_node_h * fit_scale;
    let gap_p = natural_gap_p * fit_scale;
    let gap_s = natural_gap_s * fit_scale;
    let pad_s = pad * fit_scale;

    ui.vertical_centered(|ui| {
        let (canvas_rect, _) =
            ui.allocate_exact_size(vec2(canvas_w, canvas_h), egui::Sense::hover());
        let painter = ui.painter_at(canvas_rect);
        painter.rect_filled(canvas_rect, 8.0, bg);

        let origin = canvas_rect.min;
        let mut centers: HashMap<&str, Pos2> = HashMap::new();
        for (layer_idx, (_rk, group)) in layers.iter().enumerate() {
            let count = group.len();
            for (idx_in_layer, node) in group.iter().enumerate() {
                let (cx, cy) = if graph.horizontal {
                    let x = pad_s + (layer_idx as f32) * (node_w + gap_p) + node_w * 0.5;
                    let total_h = (count as f32) * node_h + ((count - 1) as f32) * gap_s;
                    let start_y = (canvas_h - total_h) * 0.5;
                    let y = start_y + (idx_in_layer as f32) * (node_h + gap_s) + node_h * 0.5;
                    (x, y)
                } else {
                    let total_w = (count as f32) * node_w + ((count - 1) as f32) * gap_s;
                    let start_x = (canvas_w - total_w) * 0.5;
                    let x = start_x + (idx_in_layer as f32) * (node_w + gap_s) + node_w * 0.5;
                    let y = pad_s + (layer_idx as f32) * (node_h + gap_p) + node_h * 0.5;
                    (x, y)
                };
                centers.insert(&node.id, pos2(origin.x + cx, origin.y + cy));
            }
        }

        // Draw edges & arrowheads
        for e in &graph.edges {
            let Some(&p1) = centers.get(e.from.as_str()) else {
                continue;
            };
            let Some(&p2) = centers.get(e.to.as_str()) else {
                continue;
            };
            let (start, end) = if graph.horizontal {
                let dir = if p2.x >= p1.x { 1.0 } else { -1.0 };
                (
                    pos2(p1.x + dir * node_w * 0.5, p1.y),
                    pos2(p2.x - dir * node_w * 0.5, p2.y),
                )
            } else {
                let dir = if p2.y >= p1.y { 1.0 } else { -1.0 };
                (
                    pos2(p1.x, p1.y + dir * node_h * 0.5),
                    pos2(p2.x, p2.y - dir * node_h * 0.5),
                )
            };

            draw_diagram_edge(
                &painter,
                start,
                end,
                e.directed,
                e.dashed,
                &e.label,
                edge_color,
                text_color,
                pill_bg,
                11.5 * zoom * fit_scale,
            );
        }

        // Draw nodes
        let font_sz = (13.0 * zoom * fit_scale).clamp(10.0, 22.0);
        for node in &graph.nodes {
            let Some(&c) = centers.get(node.id.as_str()) else {
                continue;
            };
            let rect = Rect::from_center_size(c, vec2(node_w, node_h));
            let stroke = Stroke::new(1.8_f32, node_stroke);
            match node.shape {
                NodeShape::Rect => {
                    painter.rect_filled(rect, 4.0, node_fill);
                    painter.rect_stroke(rect, 4.0, stroke, egui::StrokeKind::Inside);
                }
                NodeShape::Rounded => {
                    painter.rect_filled(rect, 12.0, node_fill);
                    painter.rect_stroke(rect, 12.0, stroke, egui::StrokeKind::Inside);
                }
                NodeShape::Circle => {
                    let r = node_h * 0.54;
                    painter.circle_filled(c, r, node_fill);
                    painter.circle_stroke(c, r, stroke);
                }
                NodeShape::Diamond => {
                    let hw = node_w * 0.54;
                    let hh = node_h * 0.62;
                    let pts = vec![
                        pos2(c.x, c.y - hh),
                        pos2(c.x + hw, c.y),
                        pos2(c.x, c.y + hh),
                        pos2(c.x - hw, c.y),
                    ];
                    painter.add(egui::Shape::convex_polygon(pts, node_fill, stroke));
                }
            }
            let lbl = truncate_svg_label(&node.label, 19);
            painter.text(
                c,
                Align2::CENTER_CENTER,
                lbl,
                proportional_font(font_sz, true),
                text_color,
            );
        }
    });
}

fn paint_sequence_diagram_ui(ui: &mut Ui, src: &str, dark: bool, zoom: f32) {
    let bg = if dark {
        Color32::from_rgb(0x1b, 0x1f, 0x27)
    } else {
        Color32::from_rgb(0xf8, 0xfa, 0xfc)
    };
    let box_fill = if dark {
        Color32::from_rgb(0x28, 0x2f, 0x3d)
    } else {
        Color32::WHITE
    };
    let box_stroke = if dark {
        Color32::from_rgb(0x60, 0xa5, 0xfa)
    } else {
        Color32::from_rgb(0x25, 0x63, 0xeb)
    };
    let text_color = if dark {
        Color32::from_rgb(0xf1, 0xf5, 0xf9)
    } else {
        Color32::from_rgb(0x0f, 0x17, 0x2a)
    };
    let line_color = if dark {
        Color32::from_rgb(0x94, 0xa3, 0xb8)
    } else {
        Color32::from_rgb(0x64, 0x74, 0x8b)
    };

    let mut participants: Vec<(String, String)> = Vec::new();
    let mut messages: Vec<(String, String, String, bool)> = Vec::new();

    let ensure_actor = |id: &str, alias: Option<&str>, list: &mut Vec<(String, String)>| {
        if let Some(existing) = list.iter_mut().find(|(k, _)| k == id) {
            if let Some(a) = alias {
                existing.1 = a.to_string();
            }
        } else {
            list.push((id.to_string(), alias.unwrap_or(id).to_string()));
        }
    };

    for raw in src.lines().skip(1) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }
        if let Some(rest) = line
            .strip_prefix("participant ")
            .or_else(|| line.strip_prefix("actor "))
        {
            if let Some((id, alias)) = rest.split_once(" as ") {
                ensure_actor(id.trim(), Some(alias.trim()), &mut participants);
            } else {
                ensure_actor(rest.trim(), None, &mut participants);
            }
            continue;
        }
        for arrow in ["-->>", "->>", "-->", "->"] {
            if let Some(pos) = line.find(arrow) {
                let from = line[..pos].trim();
                let after = line[pos + arrow.len()..].trim();
                let (to, msg) = after
                    .split_once(':')
                    .map_or((after, ""), |(t, m)| (t.trim(), m.trim()));
                ensure_actor(from, None, &mut participants);
                ensure_actor(to, None, &mut participants);
                messages.push((
                    from.to_string(),
                    to.to_string(),
                    msg.to_string(),
                    arrow.starts_with("--"),
                ));
                break;
            }
        }
    }

    let col_w = 155.0 * zoom;
    let pad = 22.0 * zoom;
    let head_h = 36.0 * zoom;
    let row_h = 44.0 * zoom;
    let count = participants.len().max(1);
    let nat_w = pad * 2.0 + (count as f32) * col_w;
    let nat_h = pad * 2.0 + head_h + 20.0 * zoom + (messages.len().max(1) as f32) * row_h + 16.0 * zoom;
    let avail_w = ui.available_width().max(180.0);
    let fit = if nat_w > avail_w { (avail_w / nat_w).clamp(0.55, 1.0) } else { 1.0 };

    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(nat_w * fit, nat_h * fit), egui::Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 8.0, bg);
        let origin = rect.min;

        let mut actor_x: HashMap<&str, f32> = HashMap::new();
        for (idx, (id, label)) in participants.iter().enumerate() {
            let cx = origin.x + (pad + (idx as f32) * col_w + col_w * 0.5) * fit;
            actor_x.insert(id.as_str(), cx);
            let box_rect = Rect::from_center_size(
                pos2(cx, origin.y + (pad + head_h * 0.5) * fit),
                vec2(112.0 * zoom * fit, head_h * fit),
            );
            draw_dashed_segment(
                &painter,
                pos2(cx, box_rect.bottom()),
                pos2(cx, rect.bottom() - pad * fit),
                Stroke::new(1.3_f32, line_color),
            );
            painter.rect_filled(box_rect, 6.0, box_fill);
            painter.rect_stroke(box_rect, 6.0, Stroke::new(1.8_f32, box_stroke), egui::StrokeKind::Inside);
            painter.text(
                box_rect.center(),
                Align2::CENTER_CENTER,
                truncate_svg_label(label, 16),
                proportional_font(12.5 * zoom * fit, true),
                text_color,
            );
        }

        for (m_idx, (from, to, msg, dashed)) in messages.iter().enumerate() {
            let (Some(&x1), Some(&x2)) = (actor_x.get(from.as_str()), actor_x.get(to.as_str())) else {
                continue;
            };
            let y = origin.y + (pad + head_h + 28.0 * zoom + (m_idx as f32) * row_h) * fit;
            draw_diagram_edge(
                &painter,
                pos2(x1, y),
                pos2(x2, y),
                true,
                *dashed,
                msg,
                line_color,
                text_color,
                bg,
                11.5 * zoom * fit,
            );
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn draw_diagram_edge(
    painter: &egui::Painter,
    start: Pos2,
    end: Pos2,
    directed: bool,
    dashed: bool,
    label: &str,
    edge_color: Color32,
    text_color: Color32,
    label_bg: Color32,
    font_sz: f32,
) {
    let stroke = Stroke::new(1.8_f32, edge_color);
    if dashed {
        draw_dashed_segment(painter, start, end, stroke);
    } else {
        painter.line_segment([start, end], stroke);
    }

    if directed {
        let delta = end - start;
        let len = delta.length();
        if len > 2.0 {
            let dir = delta / len;
            let perp = vec2(-dir.y, dir.x);
            let arrow_len = 8.5;
            let arrow_w = 4.2;
            let tip = end;
            let left = tip - dir * arrow_len + perp * arrow_w;
            let right = tip - dir * arrow_len - perp * arrow_w;
            painter.add(egui::Shape::convex_polygon(
                vec![tip, left, right],
                edge_color,
                Stroke::NONE,
            ));
        }
    }

    if !label.is_empty() {
        let mid = pos2((start.x + end.x) * 0.5, (start.y + end.y) * 0.5 - 8.0);
        let galley = painter.layout_no_wrap(
            label.to_string(),
            proportional_font(font_sz.clamp(9.5, 16.0), false),
            text_color,
        );
        let pill = Rect::from_center_size(mid, galley.size() + vec2(8.0, 3.0));
        painter.rect_filled(pill, 4.0, label_bg);
        painter.galley(
            pos2(mid.x - galley.size().x * 0.5, mid.y - galley.size().y * 0.5),
            galley,
            text_color,
        );
    }
}

fn draw_dashed_segment(painter: &egui::Painter, a: Pos2, b: Pos2, stroke: Stroke) {
    let delta = b - a;
    let total = delta.length();
    if total < 1.0 {
        return;
    }
    let dir = delta / total;
    let dash = 5.5_f32;
    let gap = 4.0_f32;
    let mut t = 0.0;
    while t < total {
        let t_end = (t + dash).min(total);
        painter.line_segment([a + dir * t, a + dir * t_end], stroke);
        t += dash + gap;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_tex_math_into_clean_unicode() {
        let out = format_tex_math(r"\int_0^\infty \frac{\alpha^2 + \beta_1}{\sqrt{x}} dx \leq \pi");
        assert!(out.contains('∫'));
        assert!(out.contains('∞'));
        assert!(out.contains("α²"));
        assert!(out.contains("β₁"));
        assert!(out.contains("√(x)"));
        assert!(out.contains('≤'));
        assert!(out.contains('π'));
    }

    #[test]
    fn renders_mermaid_and_graphviz_diagrams_to_valid_svg() {
        let mermaid_svg = render_diagram_to_svg(
            DiagramKind::Mermaid,
            "flowchart LR\n  A[Markdown] --> B{Parser}\n  B -->|HTML| C(Preview)",
            false,
        );
        assert!(mermaid_svg.starts_with("<svg"));
        assert!(mermaid_svg.contains("Markdown"));
        assert!(mermaid_svg.contains("Preview"));

        let seq_svg = render_diagram_to_svg(
            DiagramKind::Mermaid,
            "sequenceDiagram\n  Alice->>Bob: Hello\n  Bob-->>Alice: Hi!",
            true,
        );
        assert!(seq_svg.contains("Alice"));
        assert!(seq_svg.contains("Hello"));

        let dot_svg = render_diagram_to_svg(
            DiagramKind::Graphviz,
            "digraph G { Editor -> Renderer [label=\"AST\"]; Renderer -> PDF; }",
            false,
        );
        assert!(dot_svg.contains("Editor"));
        assert!(dot_svg.contains("AST"));
    }
}
