//! 业务层：配方条件求值、操作展开与变量替换。不直接操作像素。

use pf_core::{
    ConditionField, ConditionGroup, ConditionOperator, Logic, Operation, PfError, PfResult, Recipe,
};
use regex::Regex;
use serde_json::Value as JsonValue;
use std::collections::BTreeMap;

const FORBIDDEN_FILENAME_CHARS: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];

pub fn field_key(field: ConditionField) -> &'static str {
    match field {
        ConditionField::Width => "width",
        ConditionField::Height => "height",
        ConditionField::Format => "format",
        ConditionField::SizeBytes => "size_bytes",
        ConditionField::FileName => "file_name",
        ConditionField::Exif => "exif",
    }
}

fn as_number(value: &JsonValue) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str().and_then(|s| s.parse().ok()))
}

fn compare(operator: ConditionOperator, left: &JsonValue, right: &JsonValue) -> PfResult<bool> {
    Ok(match operator {
        ConditionOperator::Eq => left == right,
        ConditionOperator::Ne => left != right,
        ConditionOperator::Gt => match (as_number(left), as_number(right)) {
            (Some(a), Some(b)) => a > b,
            _ => return Err(PfError::InvalidInput("大于比较需要数值".into())),
        },
        ConditionOperator::Lt => match (as_number(left), as_number(right)) {
            (Some(a), Some(b)) => a < b,
            _ => return Err(PfError::InvalidInput("小于比较需要数值".into())),
        },
        ConditionOperator::Contains => match (left.as_str(), right.as_str()) {
            (Some(a), Some(b)) => a.contains(b),
            _ => return Err(PfError::InvalidInput("包含比较需要字符串".into())),
        },
        ConditionOperator::Regex => match (left.as_str(), right.as_str()) {
            (Some(a), Some(b)) => Regex::new(b)
                .map_err(|e| PfError::InvalidInput(format!("正则表达式非法：{e}")))?
                .is_match(a),
            _ => return Err(PfError::InvalidInput("正则比较需要字符串".into())),
        },
    })
}

/// SDD 5.6：and 遇假即停，or 遇真即停；嵌套仅一层。
pub fn evaluate(group: &ConditionGroup, context: &BTreeMap<String, JsonValue>) -> PfResult<bool> {
    let mut result = group.logic == Logic::And;
    for condition in &group.conditions {
        let key = field_key(condition.field);
        let actual = context.get(key).unwrap_or(&JsonValue::Null);
        let hit = compare(condition.operator, actual, &condition.value)?;
        match group.logic {
            Logic::And if !hit => return Ok(false),
            Logic::Or if hit => return Ok(true),
            _ => result = hit,
        }
    }
    for nested in &group.groups {
        let hit = evaluate(nested, context)?;
        match group.logic {
            Logic::And if !hit => return Ok(false),
            Logic::Or if hit => return Ok(true),
            _ => result = hit,
        }
    }
    Ok(result)
}

pub fn validate_recipe(recipe: &Recipe) -> PfResult<()> {
    if recipe.version == 0 {
        return Err(PfError::InvalidInput("配方版本号必须大于 0".into()));
    }
    if recipe.operations.is_empty() {
        return Err(PfError::InvalidInput("配方缺少操作序列".into()));
    }
    for nested in &recipe.conditions.groups {
        if !nested.groups.is_empty() {
            return Err(PfError::InvalidInput("条件只支持嵌套一层".into()));
        }
    }
    Ok(())
}

pub fn expand_operations(recipe: &Recipe, context: &BTreeMap<String, JsonValue>) -> PfResult<Vec<Operation>> {
    validate_recipe(recipe)?;
    if evaluate(&recipe.conditions, context)? {
        Ok(recipe.operations.clone())
    } else {
        Ok(Vec::new())
    }
}

/// 变量替换在执行前完成，并过滤文件名非法字符。
pub fn substitute(template: &str, variables: &BTreeMap<String, String>) -> String {
    let mut output = template.to_string();
    for (key, value) in variables {
        let sanitized: String = value
            .chars()
            .map(|c| if FORBIDDEN_FILENAME_CHARS.contains(&c) { '_' } else { c })
            .collect();
        output = output.replace(&format!("{{{key}}}"), &sanitized);
    }
    output
}

pub fn load_recipe(db: &pf_storage::Database, id: uuid::Uuid) -> PfResult<Recipe> {
    db.list_recipes()?
        .into_iter()
        .find(|recipe| recipe.id == id)
        .ok_or_else(|| PfError::InvalidInput(format!("配方 {id} 不存在")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn context() -> BTreeMap<String, JsonValue> {
        BTreeMap::from([
            ("width".to_string(), json!(1920)),
            ("file_name".to_string(), json!("shot_01.png")),
        ])
    }

    #[test]
    fn and_short_circuits() {
        let group: ConditionGroup = serde_json::from_value(json!({
            "logic": "and",
            "conditions": [
                { "field": "width", "operator": "gt", "value": 1000 },
                { "field": "width", "operator": "gt", "value": 9999 }
            ],
            "groups": []
        }))
        .unwrap();
        assert!(!evaluate(&group, &context()).unwrap());
    }

    #[test]
    fn regex_condition_and_substitution() {
        let group: ConditionGroup = serde_json::from_value(json!({
            "logic": "or",
            "conditions": [{ "field": "file_name", "operator": "regex", "value": "^shot_\\d+\\.png$" }],
            "groups": []
        }))
        .unwrap();
        assert!(evaluate(&group, &context()).unwrap());
        let vars = BTreeMap::from([("name".to_string(), "a/b:c".to_string())]);
        assert_eq!(substitute("{name}_out", &vars), "a_b_c_out");
    }
}
