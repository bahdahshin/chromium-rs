// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/linux/dbus_interfaces/gen_dbus_interface.cc`.
//!
//! The C++ tool reads a D-Bus introspection XML file with GLib's
//! `g_dbus_node_info_new_for_xml` and writes a C++ header. Here the XML parser
//! is the trait [`NodeParser`], since GLib is not linked. [`generate`] is the
//! writing logic, and [`run`] is `main`, with the parser as an argument.

/// One argument of a method, a signal, or the property type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArgInfo {
    pub name: String,
    pub signature: String,
}

/// A method of an interface.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MethodInfo {
    pub name: String,
    /// `in_args`. `None` when the method has no input arguments.
    pub in_args: Option<Vec<ArgInfo>>,
    /// `out_args`. `None` when the method has no output arguments.
    pub out_args: Option<Vec<ArgInfo>>,
}

/// A property of an interface.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PropertyInfo {
    pub name: String,
    pub signature: String,
    /// `G_DBUS_PROPERTY_INFO_FLAGS_READABLE`.
    pub readable: bool,
    /// `G_DBUS_PROPERTY_INFO_FLAGS_WRITABLE`.
    pub writable: bool,
}

/// A signal of an interface.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignalInfo {
    pub name: String,
    /// `args`. `None` when the signal has no arguments.
    pub args: Option<Vec<ArgInfo>>,
}

/// An interface of the XML file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InterfaceInfo {
    pub name: String,
    pub methods: Vec<MethodInfo>,
    pub properties: Vec<PropertyInfo>,
    pub signals: Vec<SignalInfo>,
}

/// The parsed XML file (`GDBusNodeInfo`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NodeInfo {
    pub interfaces: Vec<InterfaceInfo>,
}

/// Parses an introspection XML file. `Err` holds the message of the parser.
pub trait NodeParser {
    fn parse(&self, xml: &str) -> Result<NodeInfo, String>;
}

/// `HeaderGuard`: the guard for the header at `header`, which is a path
/// relative to `src/`. The path is upper-cased, `/` and `.` become `_`, and
/// `_` is appended. A path that is not ASCII gives an empty name, as
/// `MaybeAsASCII()` does, so the guard is `_`.
pub fn header_guard(header: &str) -> String {
    let base = if header.is_ascii() {
        header.to_ascii_uppercase()
    } else {
        String::new()
    };
    let replaced: String = base
        .chars()
        .map(|c| if c == '/' || c == '.' { '_' } else { c })
        .collect();
    format!("{replaced}_")
}

/// `Namespace`: the C++ namespace of an interface, with `.` replaced by `_`.
pub fn namespace(interface: &str) -> String {
    interface.replace('.', "_")
}

/// `WriteParameters`: the lines of a GVariant type string, as C++ string
/// literals with a comment for each argument.
pub fn write_parameters(args: Option<&[ArgInfo]>) -> String {
    let mut output = String::new();
    match args {
        Some(args) if !args.is_empty() => {
            output.push_str("      \"(\"\n");
            for arg in args {
                output.push_str(&format!("      \"{}\"  // {}\n", arg.signature, arg.name));
            }
            output.push_str("      \")\"\n");
        }
        _ => output.push_str("      \"()\"\n"),
    }
    output
}

/// Writes the header for `xml`, as `main` does after it reads the file.
///
///
/// `input_base_name` is the base name of the XML file, and `output_path` the
/// path of the header. `Err` is the message of the parser. Like the C++, the
/// function does not check that the output path is valid.
pub fn generate(
    input_base_name: &str,
    output_path: &str,
    xml: &str,
    parser: &dyn NodeParser,
) -> Result<String, String> {
    let header_guard = header_guard(output_path);
    let node = parser
        .parse(xml)
        .map_err(|message| format!("Error parsing xml: {message}"))?;

    let mut output = String::new();
    output.push_str(&format!(
        "// This file was generated from {input_base_name}\n\n"
    ));
    output.push_str(&format!("#ifndef {header_guard}\n"));
    output.push_str(&format!("#define {header_guard}\n\n"));
    output.push_str("#include \"remoting/host/linux/gvariant_type.h\"\n\n");

    for interface in &node.interfaces {
        let namespace_name = namespace(&interface.name);
        output.push_str(&format!("namespace remoting::{namespace_name} {{\n\n"));
        for method in &interface.methods {
            output.push_str("// method\n");
            output.push_str(&format!("struct {} {{\n", method.name));
            output.push_str(&format!(
                "  static constexpr char kInterfaceName[] = \"{}\";\n",
                interface.name
            ));
            output.push_str(&format!(
                "  static constexpr char kMethodName[] = \"{}\";\n",
                method.name
            ));
            output.push_str("  static constexpr gvariant::Type kInType{\n");
            output.push_str(&write_parameters(method.in_args.as_deref()));
            output.push_str("  };\n");
            output.push_str("  static constexpr gvariant::Type kOutType{\n");
            output.push_str(&write_parameters(method.out_args.as_deref()));
            output.push_str("  };\n");
            output.push_str("};\n\n");
        }
        for property in &interface.properties {
            output.push_str("// property\n");
            output.push_str(&format!("struct {} {{\n", property.name));
            output.push_str(&format!(
                "  static constexpr char kInterfaceName[] = \"{}\";\n",
                interface.name
            ));
            output.push_str(&format!(
                "  static constexpr char kPropertyName[] = \"{}\";\n",
                property.name
            ));
            output.push_str(&format!(
                "  static constexpr gvariant::Type kType{{\"{}\"}};\n",
                property.signature
            ));
            output.push_str(&format!(
                "  static constexpr bool kReadable = {}\n",
                if property.readable { "true;" } else { "false;" }
            ));
            output.push_str(&format!(
                "  static constexpr bool kWritable = {}\n",
                if property.writable { "true;" } else { "false;" }
            ));
            output.push_str("};\n\n");
        }
        for signal in &interface.signals {
            output.push_str("// signal\n");
            output.push_str(&format!("struct {} {{\n", signal.name));
            output.push_str(&format!(
                "  static constexpr char kInterfaceName[] = \"{}\";\n",
                interface.name
            ));
            output.push_str(&format!(
                "  static constexpr char kSignalName[] = \"{}\";\n",
                signal.name
            ));
            output.push_str("  static constexpr gvariant::Type kType{\n");
            output.push_str(&write_parameters(signal.args.as_deref()));
            output.push_str("  };\n");
            output.push_str("};\n\n");
        }
        output.push_str(&format!("}}  // namespace remoting::{namespace_name}\n\n"));
    }
    output.push_str(&format!("#endif  // {header_guard}\n"));
    Ok(output)
}

/// The value of the switch `name`, as `base::CommandLine` reads it on POSIX.
/// Each argument is trimmed of ASCII whitespace, and a switch starts with `--`
/// or `-`. A switch without `=` has an empty value. `--` ends the switches. The
/// last occurrence wins. The program name, `args[0]`, is skipped.
fn switch_value(args: &[String], name: &str) -> String {
    let mut value = String::new();
    for arg in args.iter().skip(1) {
        let arg = arg.trim_matches(|c: char| c == ' ' || ('\t'..='\r').contains(&c));
        if arg == "--" {
            break;
        }
        let Some(rest) = arg
            .strip_prefix("--")
            .or_else(|| arg.strip_prefix('-'))
            .filter(|rest| !rest.is_empty())
        else {
            continue;
        };
        let (key, switch_value) = match rest.split_once('=') {
            Some((key, v)) => (key, v.to_string()),
            None => (rest, String::new()),
        };
        if key == name {
            value = switch_value;
        }
    }
    value
}

/// `main`: reads `--input` and `--output`, and writes the header. Returns the
/// exit code. Errors go to standard error, as the C++ writes them to
/// `std::cerr`.
pub fn run(args: &[String], parser: &dyn NodeParser) -> i32 {
    let input_path = switch_value(args, "input");
    let output_path = switch_value(args, "output");
    if input_path.is_empty() || output_path.is_empty() {
        eprintln!(
            "Usage: gen_dbus_interface --input=com.example.Interface.xml --output=remoting/host/linux/dbus_interfaces/com_example_Interface.h"
        );
        return 1;
    }
    if header_guard(&output_path).is_empty() {
        eprintln!("Output name is not ASCII");
        return 1;
    }
    let xml = match std::fs::read_to_string(&input_path) {
        Ok(xml) => xml,
        Err(_) => {
            // The C++ prints "Failed to read input file." and goes on with an
            // empty string, which then fails to parse.
            eprintln!("Failed to read input file.");
            String::new()
        }
    };
    let input_base_name = std::path::Path::new(&input_path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let text = match generate(&input_base_name, &output_path, &xml, parser) {
        Ok(text) => text,
        Err(message) => {
            eprintln!("{message}");
            return 1;
        }
    };
    if std::fs::write(&output_path, text).is_err() {
        eprintln!("Failed to open output file for writing.");
        return 1;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FixedParser(Result<NodeInfo, String>);

    impl NodeParser for FixedParser {
        fn parse(&self, _xml: &str) -> Result<NodeInfo, String> {
            self.0.clone()
        }
    }

    #[test]
    fn header_guard_is_upper_case_with_separators() {
        assert_eq!(
            header_guard("remoting/host/linux/dbus_interfaces/org_gnome_Mutter_DisplayConfig.h"),
            "REMOTING_HOST_LINUX_DBUS_INTERFACES_ORG_GNOME_MUTTER_DISPLAYCONFIG_H_"
        );
    }

    #[test]
    fn header_guard_of_a_non_ascii_path_is_empty_plus_underscore() {
        assert_eq!(header_guard("dir/\u{e9}.h"), "_");
    }

    #[test]
    fn namespace_replaces_dots() {
        assert_eq!(
            namespace("org.gnome.Mutter.DisplayConfig"),
            "org_gnome_Mutter_DisplayConfig"
        );
    }

    #[test]
    fn parameters_without_arguments_are_unit() {
        assert_eq!(write_parameters(None), "      \"()\"\n");
        assert_eq!(write_parameters(Some(&[])), "      \"()\"\n");
    }

    #[test]
    fn parameters_list_each_argument() {
        let args = vec![
            ArgInfo {
                name: "serial".into(),
                signature: "u".into(),
            },
            ArgInfo {
                name: "persistent".into(),
                signature: "b".into(),
            },
        ];
        assert_eq!(
            write_parameters(Some(&args)),
            "      \"(\"\n      \"u\"  // serial\n      \"b\"  // persistent\n      \")\"\n"
        );
    }

    #[test]
    fn generate_writes_methods_properties_and_signals() {
        let node = NodeInfo {
            interfaces: vec![InterfaceInfo {
                name: "org.example.Iface".into(),
                methods: vec![MethodInfo {
                    name: "Ping".into(),
                    in_args: None,
                    out_args: None,
                }],
                properties: vec![PropertyInfo {
                    name: "Level".into(),
                    signature: "i".into(),
                    readable: true,
                    writable: false,
                }],
                signals: vec![SignalInfo {
                    name: "Changed".into(),
                    args: None,
                }],
            }],
        };
        let text = generate(
            "org.example.Iface.xml",
            "remoting/host/linux/dbus_interfaces/org_example_Iface.h",
            "",
            &FixedParser(Ok(node)),
        )
        .expect("generate");
        assert!(text.starts_with(
            "// This file was generated from org.example.Iface.xml\n\n#ifndef REMOTING_HOST_LINUX_DBUS_INTERFACES_ORG_EXAMPLE_IFACE_H_\n"
        ));
        assert!(text.contains("namespace remoting::org_example_Iface {\n"));
        assert!(text.contains(
            "struct Ping {\n  static constexpr char kInterfaceName[] = \"org.example.Iface\";\n  static constexpr char kMethodName[] = \"Ping\";\n"
        ));
        assert!(text.contains("  static constexpr char kPropertyName[] = \"Level\";\n"));
        assert!(text.contains("  static constexpr gvariant::Type kType{\"i\"};\n"));
        assert!(text.contains("  static constexpr bool kReadable = true;\n"));
        assert!(text.contains("  static constexpr bool kWritable = false;\n"));
        assert!(text.contains("struct Changed {\n"));
        assert!(
            text.ends_with("#endif  // REMOTING_HOST_LINUX_DBUS_INTERFACES_ORG_EXAMPLE_IFACE_H_\n")
        );
    }

    #[test]
    fn run_without_arguments_fails() {
        let args = vec!["gen_dbus_interface".to_string()];
        assert_eq!(run(&args, &FixedParser(Ok(NodeInfo::default()))), 1);
    }

    #[test]
    fn run_reports_a_parse_error_without_writing() {
        let args = vec![
            "gen_dbus_interface".to_string(),
            "--input=/nonexistent/x.xml".to_string(),
            "--output=x.h".to_string(),
        ];
        assert_eq!(run(&args, &FixedParser(Err("bad".into()))), 1);
    }

    #[test]
    fn switch_value_takes_the_last_occurrence() {
        let args = vec![
            "prog".to_string(),
            "--input=a.xml".to_string(),
            "--input=b.xml".to_string(),
            "--output".to_string(),
        ];
        assert_eq!(switch_value(&args, "input"), "b.xml");
        assert_eq!(switch_value(&args, "output"), "");
        assert_eq!(switch_value(&args, "missing"), "");
    }

    #[test]
    fn switch_value_accepts_one_dash_and_trims_and_stops_at_terminator() {
        let args = vec![
            "prog".to_string(),
            "  -input=a.xml  ".to_string(),
            "--".to_string(),
            "--output=after-terminator.h".to_string(),
        ];
        assert_eq!(switch_value(&args, "input"), "a.xml");
        assert_eq!(switch_value(&args, "output"), "");
        // The program name is not a switch.
        let args = vec!["--input=program.xml".to_string()];
        assert_eq!(switch_value(&args, "input"), "");
    }

    #[test]
    fn generate_reports_parser_errors() {
        let result = generate("x.xml", "x.h", "<bad", &FixedParser(Err("bad".into())));
        assert_eq!(result, Err("Error parsing xml: bad".to_string()));
    }
}
