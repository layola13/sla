//! B_expr_only struct-literal disambiguation tests: in expression
//! position any name heads a struct literal (unknown names are the
//! checker's problem); in head positions followed by a block the
//! registry gate stays, so a bare identifier condition is untouched.

#[cfg(test)]
mod tests_struct_literal_expr {
    use crate::parser::{Parser, ParserOptions};
    use sla_ast::node::Node;
    use sla_ast::types::Type;

    fn parse(src: &str) -> Vec<Node> {
        let mut p = Parser::with_options(src, ParserOptions::default());
        match p.parse_program().expect("source parses") {
            Node::Program(prog) => prog.decls,
            _ => panic!("root not program"),
        }
    }

    fn first_func_body(decls: &[Node]) -> &Vec<Node> {
        decls
            .iter()
            .find_map(|d| match d {
                Node::FuncDecl(f) => Some(&f.body),
                _ => None,
            })
            .expect("func decl present")
    }

    #[test]
    fn unknown_name_literal_in_expr_position_is_struct_literal() {
        let src = "fn f() -> i64 {\n    let p = Foo { x: 1 };\n    return p.x;\n}\n";
        let decls = parse(src);
        let body = first_func_body(&decls);
        let Node::LetStmt(l) = &body[0] else {
            panic!("first stmt is a let");
        };
        let Node::StructLiteral(s) = &*l.value else {
            panic!("let value is a struct literal, got {:?}", l.value);
        };
        assert!(matches!(&*s.ty, Type::UserDefined(u) if u.name == "Foo"));
        assert_eq!(s.fields.len(), 1);
        assert_eq!(s.fields[0].name, "x");
    }

    #[test]
    fn if_condition_bare_identifier_stays_identifier() {
        let src = "fn f(x: bool) -> i64 {\n    if x { return 1; };\n    return 0;\n}\n";
        let decls = parse(src);
        let body = first_func_body(&decls);
        let Node::ExprStmt(e) = &body[0] else {
            panic!("first stmt is an expr stmt");
        };
        let Node::IfExpr(i) = &**e else {
            panic!("expr is an if");
        };
        assert!(matches!(&*i.cond, Node::Identifier(n) if n == "x"));
    }

    #[test]
    fn if_condition_unknown_name_followed_by_block_stays_identifier() {
        // `if Foo { ... }`: the `{` opens the then-block, it is not a
        // literal body — head positions keep registry disambiguation.
        let src = "fn f() -> i64 {\n    if Foo { return 1; };\n    return 0;\n}\n";
        let decls = parse(src);
        let body = first_func_body(&decls);
        let Node::ExprStmt(e) = &body[0] else {
            panic!("first stmt is an expr stmt");
        };
        let Node::IfExpr(i) = &**e else {
            panic!("expr is an if");
        };
        assert!(matches!(&*i.cond, Node::Identifier(n) if n == "Foo"));
    }

    #[test]
    fn while_condition_bare_identifier_stays_identifier() {
        let src = "fn f(x: bool) -> i64 {\n    while x { return 1; };\n    return 0;\n}\n";
        let decls = parse(src);
        let body = first_func_body(&decls);
        let Node::WhileStmt(w) = &body[0] else {
            panic!("first stmt is a while");
        };
        assert!(matches!(&*w.cond, Node::Identifier(n) if n == "x"));
    }

    #[test]
    fn known_type_literal_in_if_condition_still_parses() {
        let src = "struct Point { x: i64 }\nfn f() -> i64 {\n    if Point { x: 1 }.x == 1 { return 1; };\n    return 0;\n}\n";
        let decls = parse(src);
        let body = first_func_body(&decls);
        let Node::ExprStmt(e) = &body[0] else {
            panic!("first stmt is an expr stmt");
        };
        let Node::IfExpr(i) = &**e else {
            panic!("expr is an if");
        };
        assert!(matches!(&*i.cond, Node::BinaryExpr(_)));
    }
}
