use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn markdown_render_tree(source: &str) -> Result<String, JsValue> {
    crate::markdown_render_tree_json(source).map_err(|err| JsValue::from_str(&err.to_string()))
}

#[wasm_bindgen]
pub fn highlight(lang: &str, code: &str) -> Result<String, JsValue> {
    crate::highlight_json(lang, code).map_err(|err| JsValue::from_str(&err.to_string()))
}

#[wasm_bindgen]
pub fn list_commands() -> Result<String, JsValue> {
    crate::list_commands_json().map_err(|err| JsValue::from_str(&err.to_string()))
}

#[wasm_bindgen]
pub fn parse_slash_command(input: &str) -> Result<String, JsValue> {
    crate::parse_slash_command_json(input).map_err(|err| JsValue::from_str(&err.to_string()))
}

#[wasm_bindgen]
pub fn complete_command(prefix: &str) -> Result<String, JsValue> {
    crate::complete_command_json(prefix).map_err(|err| JsValue::from_str(&err.to_string()))
}
