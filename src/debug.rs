//! Layout inspection shared by the optional window overlay and TestApp.
use crate::geom::Rect;
use crate::paint::{self, Fonts};
use crate::theme::Palette;
use crate::ui::{AccessibilityNode, AccessibilityRole as Role, NodeId, Size2};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::time::Duration;
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;

/// Diagnostics refer to a node's position in the current semantic tree.
/// Positions can distinguish siblings even if their IDs collided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Issue {
    pub index: usize,
    pub kind: IssueKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IssueKind {
    DuplicateKey,
    Overflow,
    MissingName,
}

impl fmt::Display for IssueKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::DuplicateKey => "duplicate key",
            Self::Overflow => "overflow",
            Self::MissingName => "missing accessible name",
        })
    }
}

fn interactive(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::Tab
            | Role::Switch
            | Role::Slider
            | Role::Option
            | Role::Disclosure { .. }
            | Role::TextInput
            | Role::TextArea
    )
}

/// Inspect a semantic tree in DIP. Vertical scrolling is valid at the page
/// and dialog roots. Descendants must fit inside their layout containers.
pub fn inspect(nodes: &[AccessibilityNode], viewport: Size2) -> Vec<Issue> {
    let mut seen = HashSet::new();
    let mut parents = HashMap::new();
    let mut issues = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        let mut flag = |kind| issues.push(Issue { index, kind });
        if let Some(key) = node.key.as_deref() {
            if !seen.insert((node.parent, key)) {
                flag(IssueKind::DuplicateKey);
            }
        }
        if interactive(node.role) && node.name.trim().is_empty() {
            flag(IssueKind::MissingName);
        }
        let bounds = node.bounds;
        let (parent, scrollable) = node
            .parent
            .and_then(|id| parents.get(&id).copied())
            .unwrap_or((Rect::new(0.0, 0.0, viewport.width, viewport.height), true));
        const EPS: f32 = 0.5;
        if bounds.x < parent.x - EPS
            || bounds.right() > parent.right() + EPS
            || (!scrollable
                && (bounds.y < parent.y - EPS || bounds.bottom() > parent.bottom() + EPS))
        {
            flag(IssueKind::Overflow);
        }
        parents.insert(node.id, (bounds, node.role == Role::Dialog));
    }
    issues
}

/// The active tree only. While a modal is open the background is excluded.
/// Formatting with Display lists keys, bounds and warnings without field values.
pub struct DebugSnapshot<'a> {
    pub nodes: &'a [AccessibilityNode],
    pub viewport: Size2,
    pub dpi: u32,
    pub hovered: Option<NodeId>,
    pub active_animations: usize,
    /// CPU work through drawing (or layout only when headless), excluding presentation.
    pub elapsed: Duration,
    pub issues: Vec<Issue>,
}

impl DebugSnapshot<'_> {
    pub fn hovered_node(&self) -> Option<&AccessibilityNode> {
        self.nodes.iter().find(|node| Some(node.id) == self.hovered)
    }

    pub fn focused_node(&self) -> Option<&AccessibilityNode> {
        self.nodes.iter().find(|node| node.focused)
    }

    pub(crate) fn draw(&self, target: &ID2D1HwndRenderTarget, fonts: &Fonts, p: Palette) {
        let hovered = self.hovered_node();
        for node in self.nodes.iter().filter(|n| n.visible) {
            paint::stroke(target, node.bounds, 0.0, p.accent, 0.48, 1.0);
        }
        for issue in &self.issues {
            let node = &self.nodes[issue.index];
            if node.visible {
                paint::stroke(target, node.bounds, 0.0, p.bad, 1.0, 2.0);
            }
        }
        if let Some(node) = hovered {
            paint::stroke(target, node.bounds, 0.0, p.text, 1.0, 2.0);
        }
        let h = if self.issues.is_empty() { 52.0 } else { 74.0 };
        let y = if hovered.is_some_and(|n| n.bounds.y < h + 12.0) {
            (self.viewport.height - h - 6.0).max(0.0)
        } else {
            6.0
        };
        let panel = Rect::new(6.0, y, (self.viewport.width - 12.0).clamp(1.0, 540.0), h);
        paint::fill(target, panel, 6.0, p.card, 0.97);
        paint::stroke(target, panel, 6.0, p.line, 1.0, 1.0);
        let line = |i: f32, text: &str, ink| {
            paint::text(
                target,
                &fonts.caption,
                text,
                Rect::new(14.0, y + 4.0 + i * 22.0, (panel.w - 16.0).max(1.0), 22.0),
                ink,
                1.0,
            );
        };
        line(
            0.0,
            &format!(
                "{:.0}×{:.0} DIP   {} DPI   {:.2} ms   {} animations   F2",
                self.viewport.width,
                self.viewport.height,
                self.dpi,
                self.elapsed.as_secs_f64() * 1000.0,
                self.active_animations
            ),
            p.text,
        );
        if let Some(n) = hovered.or_else(|| self.focused_node()) {
            let b = n.bounds;
            line(
                1.0,
                &format!(
                    "{}  {:?}   ({:.0}, {:.0})   {:.0}×{:.0} DIP",
                    n.key.as_deref().unwrap_or("—"),
                    n.role,
                    b.x,
                    b.y,
                    b.w,
                    b.h
                ),
                p.text,
            );
        } else {
            line(1.0, &format!("{} nodes", self.nodes.len()), p.muted);
        }
        if let Some(first) = self.issues.first() {
            let node = &self.nodes[first.index];
            line(
                2.0,
                &format!(
                    "{} issues   {}   #{} {}",
                    self.issues.len(),
                    first.kind,
                    first.index,
                    node.key.as_deref().unwrap_or("")
                ),
                p.bad,
            );
        }
    }
}

impl fmt::Display for DebugSnapshot<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "{}×{} DIP, {} DPI, {} animations",
            self.viewport.width, self.viewport.height, self.dpi, self.active_animations
        )?;
        for (i, node) in self.nodes.iter().enumerate() {
            let r = node.bounds;
            write!(
                f,
                "#{i} {:?} {} ({:.1}, {:.1}) {:.1}×{:.1}",
                node.role,
                node.key.as_deref().unwrap_or("—"),
                r.x,
                r.y,
                r.w,
                r.h
            )?;
            if node.focused {
                write!(f, " focused")?;
            }
            if !node.enabled {
                write!(f, " disabled")?;
            }
            if !node.visible {
                write!(f, " offscreen")?;
            }
            for issue in self.issues.iter().filter(|issue| issue.index == i) {
                write!(f, " [{}]", issue.kind)?;
            }
            writeln!(f)?;
        }
        Ok(())
    }
}
