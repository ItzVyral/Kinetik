//! Réécriture des expressions AE pour QuickJS : l'arithmétique d'AE s'applique aux tableaux
//! (`value + [0, 10]`), pas celle de JavaScript. Les opérateurs `+ - * /` binaires, le `-`
//! unaire et les affectations composées (`+=`…) deviennent des appels aux fonctions du prélude
//! (`$add`, `$sub`, `$mul`, `$div`, `$neg`), qui retombent sur l'opérateur JS pour des nombres
//! ou des chaînes.
//!
//! Le code est analysé par oxc ; la réécriture se fait sur le texte, aux positions des nœuds
//! (insertions et remplacements), ce qui garde tout le reste intact (commentaires compris).

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    AssignmentExpression, AssignmentOperator, BinaryExpression, BinaryOperator, UnaryExpression,
    UnaryOperator,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType};

/// Modification du texte : à la position `at`, remplace `len` octets par `text`.
#[derive(Debug, Clone)]
struct Edit {
    at: u32,
    len: u32,
    text: String,
    /// Ordre parmi les modifications à la même position (ouvrantes : plus large d'abord ;
    /// fermantes : plus étroite d'abord).
    order: i64,
}

/// Un opérateur remplacé vient après les parenthèses fermées à la même position.
const AFTER_CLOSINGS: i64 = i64::MAX / 2;

struct Collector<'s> {
    source: &'s str,
    edits: Vec<Edit>,
}

fn call_name(op: BinaryOperator) -> Option<&'static str> {
    Some(match op {
        BinaryOperator::Addition => "$add",
        BinaryOperator::Subtraction => "$sub",
        BinaryOperator::Multiplication => "$mul",
        BinaryOperator::Division => "$div",
        _ => return None,
    })
}

impl Collector<'_> {
    fn wrap(&mut self, start: u32, end: u32, open: &str) {
        let size = i64::from(end - start);
        self.edits.push(Edit {
            at: start,
            len: 0,
            text: open.to_owned(),
            order: -size,
        });
        self.edits.push(Edit {
            at: end,
            len: 0,
            text: ")".into(),
            order: size,
        });
    }
}

impl<'a> Visit<'a> for Collector<'_> {
    fn visit_binary_expression(&mut self, it: &BinaryExpression<'a>) {
        if let Some(name) = call_name(it.operator) {
            let (l, r) = (it.left.span(), it.right.span());
            self.wrap(it.span.start, it.span.end, &format!("{name}("));
            // Entre les deux opérandes (opérateur, espaces, commentaires) : une virgule.
            self.edits.push(Edit {
                at: l.end,
                len: r.start - l.end,
                text: ",".into(),
                order: AFTER_CLOSINGS,
            });
        }
        walk::walk_binary_expression(self, it);
    }

    fn visit_unary_expression(&mut self, it: &UnaryExpression<'a>) {
        if it.operator == UnaryOperator::UnaryNegation {
            let a = it.argument.span();
            self.edits.push(Edit {
                at: it.span.start,
                len: a.start - it.span.start,
                text: "$neg(".into(),
                order: -i64::from(it.span.end - it.span.start),
            });
            self.edits.push(Edit {
                at: it.span.end,
                len: 0,
                text: ")".into(),
                order: i64::from(it.span.end - it.span.start),
            });
        }
        walk::walk_unary_expression(self, it);
    }

    fn visit_assignment_expression(&mut self, it: &AssignmentExpression<'a>) {
        let name = match it.operator {
            AssignmentOperator::Addition => Some("$add"),
            AssignmentOperator::Subtraction => Some("$sub"),
            AssignmentOperator::Multiplication => Some("$mul"),
            AssignmentOperator::Division => Some("$div"),
            _ => None,
        };
        if let Some(name) = name {
            let (l, r) = (it.left.span(), it.right.span());
            let target = &self.source[l.start as usize..l.end as usize];
            // `x += y` → `x = $add(x, y)` (la cible est relue : sans effet de bord en pratique).
            self.edits.push(Edit {
                at: l.end,
                len: r.start - l.end,
                text: format!(" = {name}({target},"),
                order: AFTER_CLOSINGS,
            });
            self.edits.push(Edit {
                at: it.span.end,
                len: 0,
                text: ")".into(),
                order: i64::from(it.span.end - it.span.start),
            });
        }
        walk::walk_assignment_expression(self, it);
    }
}

/// Code réécrit, ou le message d'erreur de syntaxe.
pub fn rewrite(source: &str) -> Result<String, String> {
    let allocator = Allocator::default();
    let ret = Parser::new(&allocator, source, SourceType::script()).parse();
    if let Some(e) = ret.diagnostics.iter().next() {
        return Err(e.to_string());
    }
    let mut c = Collector {
        source,
        edits: Vec::new(),
    };
    c.visit_program(&ret.program);
    let mut edits = c.edits;
    edits.sort_by_key(|e| (e.at, e.order));
    let mut out = String::with_capacity(source.len() + edits.len() * 6);
    let mut pos = 0usize;
    for e in edits {
        let at = e.at as usize;
        if at > pos {
            out.push_str(&source[pos..at]);
            pos = at;
        }
        out.push_str(&e.text);
        pos = pos.max(at + e.len as usize);
    }
    out.push_str(&source[pos.min(source.len())..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::rewrite;

    #[test]
    fn arithmetic_becomes_calls() {
        assert_eq!(rewrite("value + [0, 10]").unwrap(), "$add(value,[0, 10])");
        assert_eq!(rewrite("a + b * c").unwrap(), "$add(a,$mul(b,c))");
        assert_eq!(rewrite("a - b - c").unwrap(), "$sub($sub(a,b),c)");
        assert_eq!(rewrite("(a + b) / 2").unwrap(), "$div(($add(a,b)),2)");
        assert_eq!(rewrite("-v").unwrap(), "$neg(v)");
        assert_eq!(rewrite("x += [1, 2]").unwrap(), "x = $add(x,[1, 2])");
    }

    #[test]
    fn other_code_is_untouched() {
        let src = "var s = 1; // commentaire\nif (time < 1) { s } else { s }";
        assert_eq!(rewrite(src).unwrap(), src);
        assert_eq!(rewrite("a % b > 2 && !c").unwrap(), "a % b > 2 && !c");
        assert_eq!(
            rewrite("s = 1 + 0.02*onBeat(); [value[0]*s, value[1]*s]").unwrap(),
            "s = $add(1,$mul(0.02,onBeat())); [$mul(value[0],s), $mul(value[1],s)]"
        );
    }

    #[test]
    fn syntax_errors_are_reported() {
        assert!(rewrite("value +").is_err());
    }
}
