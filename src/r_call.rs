// A call in the R code, and which argument of its function each of its values goes to.

use crate::{call_fn_name, called_package};
use tree_sitter::Node;

/// The operator of an expression, `special` for one such as %in%, and nothing for other code.
pub fn operator(n: Node) -> &'static str {
    n.child_by_field_name("operator").map_or("", |o| o.kind())
}

/// What the brackets around an expression hold.
pub fn inside(mut n: Node) -> Node {
    while let Some(body) = n.child_by_field_name("body").filter(|_| n.kind() == "parenthesized_expression") {
        n = body;
    }
    n
}

/// Where the value of an argument is.
#[derive(Clone, Copy, PartialEq)]
pub enum Argument<'t> {
    Given(Node<'t>),
    Missing,
    /// It may be in the `...` that the call passes on.
    MayBeInDots,
}

/// A call as R's parser has it, for which x |> f(y) is f(x, y).
#[derive(Clone, Copy)]
pub struct Call<'t> {
    pub node: Node<'t>,
    pub piped: Option<Node<'t>>,
}

impl<'t> Call<'t> {
    /// The call an expression is, in brackets or not.
    pub fn of(n: Node<'t>) -> Option<Call<'t>> {
        let n = inside(n);
        let (node, piped) = match operator(n) {
            "|>" => (n.child_by_field_name("rhs")?, n.child_by_field_name("lhs")),
            _ => (n, None),
        };
        (node.kind() == "call").then_some(Call { node, piped })
    }

    /// Whether the function is called by one of these names, alone or as `package::name`.
    pub fn is(&self, src: &str, package: &str, names: &[&str]) -> bool {
        call_fn_name(&self.node, src.as_bytes()).is_some_and(|name| names.contains(&name))
            && called_package(&self.node, src.as_bytes()).is_none_or(|p| p == package)
    }

    /// The arguments the call gives, each with its name and value. One may be empty, as the second in
    /// f(x, , y).
    pub fn given(&self, src: &'t str) -> Vec<(Option<&'t str>, Option<Node<'t>>)> {
        let mut given = Vec::new();
        if let Some(arguments) = self.node.child_by_field_name("arguments") {
            let mut c = arguments.walk();
            let mut is_empty = true;
            for part in arguments.children(&mut c) {
                match part.kind() {
                    "argument" => {
                        let name = part.child_by_field_name("name").map(|n| crate::unquoted(&src[n.byte_range()]));
                        given.push((name, part.child_by_field_name("value")));
                        is_empty = false;
                    }
                    "comma" => {
                        if is_empty {
                            given.push((None, None));
                        }
                        is_empty = true;
                    }
                    _ => {}
                }
            }
        }
        // x |> f(y = _) has x where the _ is.
        if let Some(piped) = self.piped {
            match given.iter_mut().find(|(_, value)| value.is_some_and(|n| &src[n.byte_range()] == "_")) {
                Some(place) => place.1 = Some(piped),
                None => given.insert(0, (None, Some(piped))),
            }
        }
        given
    }

    /// The value for the argument `wanted` of a function whose arguments up to any `...` are `formals`:
    /// by its whole name, else by the beginning of it, else by its place among those left.
    pub fn argument(&self, src: &'t str, formals: &[&str], wanted: &str) -> Argument<'t> {
        let mut left = formals.to_vec();
        let (named, unnamed): (Vec<_>, Vec<_>) = self.given(src).into_iter().partition(|(name, _)| name.is_some());
        let found = |value: Option<Node<'t>>| value.map_or(Argument::Missing, Argument::Given);
        for whole in [true, false] {
            for &(name, value) in &named {
                let name = name.unwrap_or_default();
                let fits = |formal: &str| if whole { formal == name } else { !name.is_empty() && formal.starts_with(name) };
                // By the first pass a whole name is taken, so it is not among those a beginning can be of.
                let at: Vec<usize> = (0..left.len()).filter(|i| fits(left[*i])).collect();
                if at.len() == 1 && (whole || !formals.contains(&name)) && left.remove(at[0]) == wanted {
                    return found(value);
                }
            }
        }
        for (formal, (_, value)) in left.iter().zip(&unnamed) {
            if value.is_some_and(|v| v.kind() == "dots") {
                break;
            }
            if *formal == wanted {
                return found(*value);
            }
        }
        let passes_dots = unnamed.iter().any(|(_, value)| value.is_some_and(|v| v.kind() == "dots"));
        if passes_dots { Argument::MayBeInDots } else { Argument::Missing }
    }
}

/// What a string holds as it is written, without its quotes. None for other code.
pub fn text_of<'t>(argument: Argument<'t>, src: &'t str) -> Option<&'t str> {
    let Argument::Given(n) = argument else { return None };
    (n.kind() == "string").then(|| crate::unquoted(&src[n.byte_range()]))
}
