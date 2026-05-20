use tree_sitter_http::LANGUAGE;

fn main() {
    // 测试 HTTP 响应
    let code = "HTTP/1.1 200 OK\nDate: Wed, 21 Oct 2015 07:28:00 GMT\nContent-Type: text/html\n\n<body>";
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&LANGUAGE.into()).unwrap();

    let tree = parser.parse(code, None).unwrap();
    println!("=== HTTP Response Syntax Tree ===");
    println!("Root: {:#?}", tree.root_node());

    fn print_node(node: &tree_sitter::Node, code: &str, indent: usize) {
        let text = &code[node.byte_range()];
        println!("{:indent$}{}: {:?}", "", node.kind(), text);
        for child in node.children(&mut node.walk()) {
            print_node(&child, code, indent + 2);
        }
    }

    print_node(&tree.root_node(), code, 0);
}
