// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/web_ui.h`.
//!
//! The C++ overloads of `CallJavascriptFunctionUnsafe` are one method that
//! takes a slice of arguments; the call with no arguments passes `&[]`.
//! `GetValue<T>` returns owned copies of the values (C++ returns references).

use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use chromium_base::value::{Dict, List, Value};
use content_public_s2::bindings_policy::BindingsPolicySet;
use url_s2::gurl::GURL;

use crate::stand_ins::{RenderFrameHost, WebContentsRef, WebUIController};
use crate::web_ui_message_handler::WebUIMessageHandler;

/// `WebUI::TypeID`: an opaque identifier of a WebUI type.
pub type TypeID = usize;

/// `WebUI::kNoWebUI`: the type of a page that does not use the WebUI system.
pub const NO_WEB_UI: TypeID = 0;

/// `WebUI::MessageCallback`: called with the arguments list of a message.
pub type MessageCallback = Rc<dyn Fn(&List)>;

/// `content::WebUI`. A WebUI sets up the datasources and message handlers for
/// a given HTML-based UI.
pub trait WebUI {
    /// `WebUI::GetWebContents`.
    fn get_web_contents(&self) -> Option<&dyn WebContentsRef>;
    /// `WebUI::GetController`.
    fn get_controller(&self) -> Option<&dyn WebUIController>;
    /// `WebUI::SetController`.
    fn set_controller(&mut self, controller: Box<dyn WebUIController>);
    /// `WebUI::GetRenderFrameHost`. `None` while the WebUI is not yet
    /// associated with a frame, or in tests where it is mocked.
    fn get_render_frame_host(&self) -> Option<&dyn RenderFrameHost>;
    /// `WebUI::GetDeviceScaleFactor`.
    fn get_device_scale_factor(&self) -> f32;
    /// `WebUI::GetOverriddenTitle`. Empty when the title is not overridden.
    fn get_overridden_title(&self) -> &[u16];
    /// `WebUI::OverrideTitle`.
    fn override_title(&mut self, title: &[u16]);
    /// `WebUI::GetBindings`.
    fn get_bindings(&self) -> BindingsPolicySet;
    /// `WebUI::SetBindings`.
    fn set_bindings(&mut self, bindings: BindingsPolicySet);
    /// `WebUI::GetRequestableSchemes`.
    fn get_requestable_schemes(&self) -> &[String];
    /// `WebUI::AddRequestableScheme`.
    fn add_requestable_scheme(&mut self, scheme: &str);
    /// `WebUI::AddMessageHandler`.
    fn add_message_handler(&mut self, handler: Box<dyn WebUIMessageHandler>);
    /// `WebUI::RegisterMessageCallback`. If the message is already registered,
    /// the call has no effect.
    fn register_message_callback(&mut self, message: &str, callback: MessageCallback);
    /// `WebUI::ProcessWebUIMessage`.
    fn process_web_ui_message(&mut self, source_url: &GURL, message: &str, args: List);
    /// `WebUI::CanCallJavascript`.
    fn can_call_javascript(&self) -> bool;
    /// `WebUI::CallJavascriptFunctionUnsafe`, with all its overloads. The
    /// arguments are the values of the call, in order.
    fn call_javascript_function_unsafe(&mut self, function_name: &str, args: &[Value]);
    /// `WebUI::GetHandlersForTesting`.
    fn get_handlers_for_testing(&mut self) -> &mut Vec<Box<dyn WebUIMessageHandler>>;
}

/// `WebUI::GetValue<bool>`.
///
/// # Panics
///
/// Panics if the value is not a boolean, as the C++ `GetBool()` CHECKs.
pub fn get_value_bool(value: &Value) -> bool {
    value
        .as_bool()
        .unwrap_or_else(|| panic!("WebUI: the value is not a boolean"))
}

/// `WebUI::GetValue<int>`.
///
/// # Panics
///
/// Panics if the value is not an integer, as the C++ `GetInt()` CHECKs.
pub fn get_value_int(value: &Value) -> i32 {
    value
        .as_int()
        .unwrap_or_else(|| panic!("WebUI: the value is not an integer"))
}

/// `WebUI::GetValue<const std::string&>`, as an owned copy.
///
/// # Panics
///
/// Panics if the value is not a string, as the C++ `GetString()` CHECKs.
pub fn get_value_string(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or_else(|| panic!("WebUI: the value is not a string"))
        .to_string()
}

/// `WebUI::GetValue<const base::DictValue&>`, as an owned copy.
///
/// # Panics
///
/// Panics if the value is not a dictionary, as the C++ `GetDict()` CHECKs.
pub fn get_value_dict(value: &Value) -> Dict {
    value
        .as_dict()
        .unwrap_or_else(|| panic!("WebUI: the value is not a dictionary"))
        .clone()
}

/// `WebUI::GetValue<const base::ListValue&>`, as an owned copy.
///
/// # Panics
///
/// Panics if the value is not a list, as the C++ `GetList()` CHECKs.
pub fn get_value_list(value: &Value) -> List {
    value
        .as_list()
        .unwrap_or_else(|| panic!("WebUI: the value is not a list"))
        .clone()
}

/// A type that a message argument is converted to, as `WebUI::GetValue<T>`.
pub trait WebUIArg: Sized {
    /// Converts one list element.
    ///
    /// # Panics
    ///
    /// Panics if the element has another type, as the C++ getters CHECK.
    fn from_value(value: &Value) -> Self;
}

impl WebUIArg for bool {
    fn from_value(value: &Value) -> Self {
        get_value_bool(value)
    }
}

impl WebUIArg for i32 {
    fn from_value(value: &Value) -> Self {
        get_value_int(value)
    }
}

impl WebUIArg for String {
    fn from_value(value: &Value) -> Self {
        get_value_string(value)
    }
}

impl WebUIArg for Dict {
    fn from_value(value: &Value) -> Self {
        get_value_dict(value)
    }
}

impl WebUIArg for List {
    fn from_value(value: &Value) -> Self {
        get_value_list(value)
    }
}

/// The argument types of a message handler callback, as the tuple of the C++
/// `Args...` pack. `()` takes no arguments.
pub trait WebUIArgs: Sized {
    /// The number of arguments.
    const COUNT: usize;
    /// Converts the list of a message into the arguments, as
    /// `WebUI::Call<...>::Impl` does.
    ///
    /// # Panics
    ///
    /// Panics if the list does not have exactly `COUNT` elements, as the C++
    /// `CHECK_EQ` does, or if an element has the wrong type.
    fn from_list(message: &str, list: &List) -> Self;
}

/// Converts the next list element, as `list[Is]` does in the C++.
fn next_element<A: WebUIArg>(element: Option<&Value>) -> A {
    A::from_value(element.unwrap_or_else(|| panic!("WebUI: missing message argument")))
}

impl WebUIArgs for () {
    const COUNT: usize = 0;

    fn from_list(message: &str, list: &List) -> Self {
        assert!(
            list.is_empty(),
            "WebUI message {message}: wrong number of arguments"
        );
    }
}

macro_rules! impl_web_ui_args {
    ($($name:ident),+) => {
        impl<$($name: WebUIArg),+> WebUIArgs for ($($name,)+) {
            const COUNT: usize = 0 $(+ { let _counted: Option<$name> = None; 1 })+;

            fn from_list(message: &str, list: &List) -> Self {
                assert!(
                    list.len() == Self::COUNT,
                    "WebUI message {message}: wrong number of arguments"
                );
                let mut elements = list.iter();
                let _ = &mut elements;
                ($(next_element::<$name>(elements.next()),)+)
            }
        }
    };
}

// The C++ takes any number of arguments. Tuples of up to eight are supported.
impl_web_ui_args!(A);
impl_web_ui_args!(A, B);
impl_web_ui_args!(A, B, C);
impl_web_ui_args!(A, B, C, D);
impl_web_ui_args!(A, B, C, D, E);
impl_web_ui_args!(A, B, C, D, E, F);
impl_web_ui_args!(A, B, C, D, E, F, G);
impl_web_ui_args!(A, B, C, D, E, F, G, H);

/// `WebUI::Call<std::index_sequence<Is...>, Args...>`: unpacks a list and
/// invokes a callback with its elements as the arguments.
pub struct Call<Args>(PhantomData<Args>);

impl<Args: WebUIArgs> Call<Args> {
    /// `WebUI::Call<std::index_sequence<Is...>, Args...>::Impl`: checks the
    /// number of arguments, converts them, and calls `callback`.
    ///
    /// # Panics
    ///
    /// Panics as `WebUIArgs::from_list` does.
    pub fn call_impl(callback: &dyn Fn(Args), message: &str, list: &List) {
        callback(Args::from_list(message, list));
    }
}

/// `WebUI::RegisterHandlerCallback`: registers a typed callback for a message.
/// The list of the message is converted to `Args` before the callback runs.
pub fn register_handler_callback<Args: WebUIArgs + 'static>(
    web_ui: &mut dyn WebUI,
    message: &str,
    callback: Rc<dyn Fn(Args)>,
) {
    let message_name = message.to_string();
    web_ui.register_message_callback(
        message,
        Rc::new(move |list: &List| {
            Call::<Args>::call_impl(&*callback, &message_name, list);
        }),
    );
}

/// Shared handle to a WebUI, as the message handlers keep it.
pub type WebUiHandle = Rc<RefCell<dyn WebUI>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_value_converts_matching_types() {
        assert!(get_value_bool(&Value::from(true)));
        assert_eq!(get_value_int(&Value::from(7)), 7);
        assert_eq!(get_value_string(&Value::from("abc")), "abc");
        assert!(get_value_dict(&Value::Dict(Dict::new())).is_empty());
        assert!(get_value_list(&Value::List(List::new())).is_empty());
    }

    #[test]
    #[should_panic(expected = "not a boolean")]
    fn get_value_bool_checks_the_type() {
        get_value_bool(&Value::from(1));
    }

    #[test]
    #[should_panic(expected = "not a string")]
    fn get_value_string_checks_the_type() {
        get_value_string(&Value::from(1));
    }

    #[test]
    fn call_impl_unpacks_the_list_in_order() {
        let list = vec![Value::from(true), Value::from(-3)];
        let seen = RefCell::new(None);
        Call::<(bool, i32)>::call_impl(
            &|args: (bool, i32)| *seen.borrow_mut() = Some(args),
            "message",
            &list,
        );
        assert_eq!(*seen.borrow(), Some((true, -3)));
    }

    #[test]
    #[should_panic(expected = "wrong number of arguments")]
    fn call_impl_checks_the_count() {
        let list = vec![Value::from(true)];
        Call::<(bool, i32)>::call_impl(&|_args: (bool, i32)| {}, "message", &list);
    }

    #[test]
    fn call_impl_unpacks_more_than_four_arguments() {
        let list = vec![
            Value::from(true),
            Value::from(1),
            Value::from(2),
            Value::from(3),
            Value::from(4),
        ];
        let seen = RefCell::new(None);
        Call::<(bool, i32, i32, i32, i32)>::call_impl(
            &|args: (bool, i32, i32, i32, i32)| *seen.borrow_mut() = Some(args),
            "message",
            &list,
        );
        assert_eq!(*seen.borrow(), Some((true, 1, 2, 3, 4)));
    }

    #[test]
    fn empty_argument_list_has_no_arguments() {
        <() as WebUIArgs>::from_list("message", &List::new());
        assert_eq!(<(bool, i32) as WebUIArgs>::COUNT, 2);
        assert_eq!(<() as WebUIArgs>::COUNT, 0);
    }
}
