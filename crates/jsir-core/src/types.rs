use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum JsType {
    Unknown,
    Number,
    String,
    Boolean,
    Null,
    Undefined,
    Object,
    Array,
    Function,
    Symbol,
    BigInt,
    Union(Vec<JsType>),
}

impl JsType {
    pub fn is_primitive(&self) -> bool {
        matches!(
            self,
            JsType::Number
                | JsType::String
                | JsType::Boolean
                | JsType::Null
                | JsType::Undefined
                | JsType::Symbol
                | JsType::BigInt
        )
    }

    pub fn is_known(&self) -> bool {
        !matches!(self, JsType::Unknown)
    }

    pub fn join(&self, other: &JsType) -> JsType {
        if self == other {
            return self.clone();
        }
        match (self, other) {
            (JsType::Unknown, _) | (_, JsType::Unknown) => JsType::Unknown,
            (a, b) => JsType::Union(vec![a.clone(), b.clone()]),
        }
    }
}
