// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Prints a view hierarchy for debuggers, `views::debug::ViewDebugWrapper`
//! and `PrintViewHierarchy` (`ui/views/debug/debugger_utils.h` and `.cc`).

/// Bounds of a view, `<x, y, width, height>`.
pub type BoundsTuple = (i32, i32, i32, i32);

/// A view as seen by the debugger. Debugger extensions read views through
/// this trait, so that they keep working when the view class changes.
pub trait ViewDebugWrapper {
    fn get_view_class_name(&self) -> String;
    fn get_id(&self) -> i32;
    fn get_bounds(&self) -> BoundsTuple;
    fn get_visible(&self) -> bool;
    fn get_needs_layout(&self) -> bool;
    fn get_enabled(&self) -> bool;
    fn is_paint_locked(&self) -> bool;
    fn get_children(&self) -> Vec<&dyn ViewDebugWrapper>;

    /// Calls `callback` with the name and value of each property. The default
    /// has no properties.
    fn for_all_properties(&self, _callback: &mut dyn FnMut(&str, &str)) {}

    /// The address of the view, if it is known. The default is `None`.
    fn get_address(&self) -> Option<isize> {
        None
    }
}

/// An attribute string of the form `name="value"`.
fn attribute_string(name: &str, value: &str) -> String {
    format!("{name}=\"{value}\"")
}

/// Formats the bounds as `x y WxH`.
fn bounds_to_string(bounds: BoundsTuple) -> String {
    format!("{} {} {}x{}", bounds.0, bounds.1, bounds.2, bounds.3)
}

/// Formats the address as lowercase hexadecimal with a `0x` prefix.
fn ptr_to_string(value: isize) -> String {
    format!("0x{:x}", value as usize)
}

fn get_attribute_strings(view: &dyn ViewDebugWrapper, verbose: bool) -> Vec<String> {
    let mut attributes = Vec::new();
    if verbose {
        view.for_all_properties(&mut |name, value| {
            attributes.push(format!("{name}=\"{value}\""));
        });
    } else {
        if let Some(address) = view.get_address() {
            attributes.push(attribute_string("address", &ptr_to_string(address)));
        }
        attributes.push(attribute_string(
            "bounds",
            &bounds_to_string(view.get_bounds()),
        ));
        attributes.push(attribute_string("enabled", bool_text(view.get_enabled())));
        attributes.push(attribute_string("id", &int_text(view.get_id())));
        attributes.push(attribute_string(
            "needs-layout",
            bool_text(view.get_needs_layout()),
        ));
        if view.is_paint_locked() {
            attributes.push(attribute_string("paint-locked", "true"));
        }
        attributes.push(attribute_string("visible", bool_text(view.get_visible())));
    }
    attributes
}

/// Formats an integer in decimal.
fn int_text(value: i32) -> String {
    value.to_string()
}

fn bool_text(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

/// The indentation of an element, or of its attribute lines.
fn padded_line(current_depth: usize, attribute_line: bool) -> String {
    const ELEMENT_INDENT: usize = 2;
    const ATTRIBUTE_INDENT: usize = 4;
    let padding = if attribute_line {
        current_depth * ELEMENT_INDENT + ATTRIBUTE_INDENT
    } else {
        current_depth * ELEMENT_INDENT
    };
    " ".repeat(padding)
}

fn print_view_hierarchy_impl(
    view: &dyn ViewDebugWrapper,
    verbose: bool,
    current_depth: usize,
) -> String {
    // A line is wrapped before it would pass this many bytes.
    const COLUMN_LIMIT: usize = 240;
    let class_name = view.get_view_class_name();
    let mut output = String::new();
    let mut line = format!("{}<{}", padded_line(current_depth, false), class_name);
    for attribute in get_attribute_strings(view, verbose) {
        if line.len() + attribute.len() + 1 > COLUMN_LIMIT {
            // Start a new line. It fits one attribute even past the limit.
            output.push_str(&line);
            output.push('\n');
            line = padded_line(current_depth, true) + &attribute;
        } else {
            // Keep the attribute on this line.
            line.push(' ');
            line.push_str(&attribute);
        }
    }
    output.push_str(&line);

    let children = view.get_children();
    if !children.is_empty() {
        output.push_str(">\n");
        for child in children {
            output.push_str(&print_view_hierarchy_impl(
                child,
                verbose,
                current_depth + 1,
            ));
        }
        output.push_str(&format!(
            "{}</{}>\n",
            padded_line(current_depth, false),
            class_name
        ));
    } else {
        // A view without children closes itself.
        output.push_str(" />\n");
    }
    output
}

/// Returns the view and its children as indented text, one element per
/// line. With `verbose`, every property is printed. Otherwise the address,
/// bounds, enabled state, id, layout state, paint lock and visibility are.
pub fn print_view_hierarchy(view: &dyn ViewDebugWrapper, verbose: bool) -> String {
    print_view_hierarchy_impl(view, verbose, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeView {
        name: &'static str,
        id: i32,
        bounds: BoundsTuple,
        address: Option<isize>,
        paint_locked: bool,
        children: Vec<FakeView>,
    }

    impl FakeView {
        fn leaf(name: &'static str, id: i32) -> Self {
            Self {
                name,
                id,
                bounds: (1, 2, 3, 4),
                address: None,
                paint_locked: false,
                children: Vec::new(),
            }
        }
    }

    impl ViewDebugWrapper for FakeView {
        fn get_view_class_name(&self) -> String {
            self.name.to_string()
        }
        fn get_id(&self) -> i32 {
            self.id
        }
        fn get_bounds(&self) -> BoundsTuple {
            self.bounds
        }
        fn get_visible(&self) -> bool {
            true
        }
        fn get_needs_layout(&self) -> bool {
            false
        }
        fn get_enabled(&self) -> bool {
            true
        }
        fn is_paint_locked(&self) -> bool {
            self.paint_locked
        }
        fn get_children(&self) -> Vec<&dyn ViewDebugWrapper> {
            self.children
                .iter()
                .map(|c| c as &dyn ViewDebugWrapper)
                .collect()
        }
        fn get_address(&self) -> Option<isize> {
            self.address
        }
    }

    #[test]
    fn leaf_is_self_closing_with_the_short_attributes() {
        let view = FakeView::leaf("View", 5);
        assert_eq!(
            print_view_hierarchy(&view, false),
            "<View bounds=\"1 2 3x4\" enabled=\"true\" id=\"5\" needs-layout=\"false\" visible=\"true\" />\n"
        );
    }

    #[test]
    fn address_and_paint_lock_are_printed_when_known() {
        let mut view = FakeView::leaf("View", 1);
        view.address = Some(255);
        view.paint_locked = true;
        assert_eq!(
            print_view_hierarchy(&view, false),
            "<View address=\"0xff\" bounds=\"1 2 3x4\" enabled=\"true\" id=\"1\" needs-layout=\"false\" paint-locked=\"true\" visible=\"true\" />\n"
        );
    }

    #[test]
    fn children_are_indented_and_closed() {
        let mut parent = FakeView::leaf("Parent", 1);
        parent.children.push(FakeView::leaf("Child", 2));
        let text = print_view_hierarchy(&parent, false);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("<Parent "));
        assert!(lines[0].ends_with(">"));
        assert!(lines[1].starts_with("  <Child "));
        assert!(lines[1].ends_with(" />"));
        assert_eq!(lines[2], "</Parent>");
    }

    #[test]
    fn long_lines_are_wrapped_at_the_column_limit() {
        struct Props;
        impl ViewDebugWrapper for Props {
            fn get_view_class_name(&self) -> String {
                "V".to_string()
            }
            fn get_id(&self) -> i32 {
                0
            }
            fn get_bounds(&self) -> BoundsTuple {
                (0, 0, 0, 0)
            }
            fn get_visible(&self) -> bool {
                false
            }
            fn get_needs_layout(&self) -> bool {
                false
            }
            fn get_enabled(&self) -> bool {
                false
            }
            fn is_paint_locked(&self) -> bool {
                false
            }
            fn get_children(&self) -> Vec<&dyn ViewDebugWrapper> {
                Vec::new()
            }
            fn for_all_properties(&self, callback: &mut dyn FnMut(&str, &str)) {
                let long = "x".repeat(200);
                callback("a", &long);
                callback("b", &long);
            }
        }
        let text = print_view_hierarchy(&Props, true);
        // The second attribute does not fit on the first line, so it starts
        // a new line, indented for attributes. The self-closing end follows it.
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("<V a=\"xxx"));
        assert_eq!(lines[1], format!("    b=\"{}\" />", "x".repeat(200)));
    }

    #[test]
    fn default_address_is_none() {
        struct Plain;
        impl ViewDebugWrapper for Plain {
            fn get_view_class_name(&self) -> String {
                String::new()
            }
            fn get_id(&self) -> i32 {
                0
            }
            fn get_bounds(&self) -> BoundsTuple {
                (0, 0, 0, 0)
            }
            fn get_visible(&self) -> bool {
                false
            }
            fn get_needs_layout(&self) -> bool {
                false
            }
            fn get_enabled(&self) -> bool {
                false
            }
            fn is_paint_locked(&self) -> bool {
                false
            }
            fn get_children(&self) -> Vec<&dyn ViewDebugWrapper> {
                Vec::new()
            }
        }
        assert_eq!(Plain.get_address(), None);
    }
}
