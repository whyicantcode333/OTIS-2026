use ideeditor::model::{
    analyzer::{
        SearchQuery, SourceLanguage, SymbolKind, extract_symbols_for_document, find_all_matches,
        replace_all,
    },
    document::{Document, Workspace},
    formatter::{format_python_code, format_rust_code},
    history::TextEditCommand,
};
use std::fs;
use tempfile::tempdir;

#[test]
fn full_document_pipeline_works_without_gui_or_real_user_files() {
    let temp = tempdir().expect("Временный каталог должен создаваться");
    let source_path = temp.path().join("sample.rs");
    let saved_path = temp.path().join("sample_formatted.rs");
    fs::write(
        &source_path,
        "fn main() {   \nlet value = 10;   \nprintln!(\"{}\", value);\n}\n",
    )
    .unwrap();

    let mut workspace = Workspace::new();
    let (doc_id, created) = workspace.open_doc(&source_path).unwrap();
    assert!(created);

    let doc = workspace.get_mut(doc_id).unwrap();
    let original = doc.current_content.clone();
    let insert_pos = original.find("10").unwrap();
    let edit = TextEditCommand::new(
        insert_pos,
        "10",
        "42",
        insert_pos as i32,
        (insert_pos + 2) as i32,
    );
    let mut edited = original.clone();
    edit.apply(&mut edited).unwrap();
    doc.history.record(edit);
    doc.update_text(edited.clone());
    assert!(doc.is_dirty);
    assert!(doc.current_content.contains("42"));

    let mut undo_text = doc.current_content.clone();
    doc.history.undo(&mut undo_text).unwrap();
    assert_eq!(undo_text, original);
    let mut redo_text = undo_text;
    doc.history.redo(&mut redo_text).unwrap();
    assert_eq!(redo_text, edited);

    let formatted = format_rust_code(&redo_text);
    assert!(formatted.contains("    let value = 42;"));
    assert!(!formatted.contains("   \n"));

    let query = SearchQuery {
        pattern: r"value\s*=\s*(\d+)".to_string(),
        use_regex: true,
        case_sensitive: true,
    };
    let found = find_all_matches(&formatted, &query).unwrap();
    assert_eq!(found.len(), 1);
    let (replaced, count) = replace_all(&formatted, &query, "answer = $1").unwrap();
    assert_eq!(count, 1);
    assert!(replaced.contains("let answer = 42;"));

    doc.update_text(replaced.clone());
    assert!(doc.toggle_breakpoint(2));
    assert!(doc.toggle_breakpoint(3));
    assert_eq!(doc.sorted_breakpoints(), vec![2, 3]);
    doc.save_as(&saved_path).unwrap();
    assert!(!doc.is_dirty);

    let loaded = Document::open_from_path(99, &saved_path).unwrap();
    assert_eq!(loaded.current_content, replaced);
    assert!(loaded.current_content.contains("answer = 42"));
}

#[test]
fn workspace_reuses_open_tab_and_keeps_each_document_state_isolated() {
    let temp = tempdir().unwrap();
    let first_path = temp.path().join("first.rs");
    let second_path = temp.path().join("second.rs");
    fs::write(&first_path, "fn first() {}\n").unwrap();
    fs::write(&second_path, "fn second() {}\n").unwrap();

    let mut workspace = Workspace::new();
    let (first_id, first_created) = workspace.open_doc(&first_path).unwrap();
    let (second_id, second_created) = workspace.open_doc(&second_path).unwrap();
    assert!(first_created && second_created);
    assert_ne!(first_id, second_id);

    workspace.get_mut(first_id).unwrap().toggle_breakpoint(1);
    workspace
        .get_mut(second_id)
        .unwrap()
        .update_text("fn changed() {}\n".to_string());

    let (same_first_id, created_again) = workspace.open_doc(&first_path).unwrap();
    assert_eq!(same_first_id, first_id);
    assert!(!created_again);
    assert_eq!(workspace.active_doc().map(|doc| doc.id), Some(first_id));
    assert_eq!(
        workspace.get(first_id).unwrap().sorted_breakpoints(),
        vec![1]
    );
    assert!(workspace.get(second_id).unwrap().is_dirty);
}

#[test]
fn workspace_reuses_path_aliases_and_keeps_other_open_files_safe_when_saving() {
    let temp = tempdir().unwrap();
    let path = temp.path().join("example.rs");
    let sub = temp.path().join("sub");
    fs::write(&path, "fn original() {}\n").unwrap();
    fs::create_dir(&sub).unwrap();
    let alias = sub.join("..").join("example.rs");

    let mut workspace = Workspace::new();
    let (id, _) = workspace.open_doc(&path).unwrap();
    assert_eq!(workspace.open_doc(&alias), Ok((id, false)));
    let other_id = workspace.create_empty_doc();
    let other = workspace.get_mut(other_id).unwrap();
    other.update_text("fn other() {}\n".into());
    assert!(workspace.save_doc_as(other_id, &alias).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "fn original() {}\n");
    assert!(workspace.get(other_id).unwrap().is_dirty);
    assert!(workspace.get(other_id).unwrap().file_path.is_none());
    assert!(workspace.save_doc_as(id, &alias).is_ok());
}

#[test]
fn multilanguage_outline_and_python_formatting_pipeline_works_across_c_cpp_and_python() {
    let temp = tempdir().expect("Временный каталог должен создаваться");
    let c_path = temp.path().join("kernel.c");
    let cpp_path = temp.path().join("renderer.cpp");
    let py_path = temp.path().join("pipeline.py");

    fs::write(
        &c_path,
        "#define BUF_SIZE 256\ntypedef unsigned int u32;\nstruct Packet { int len; };\nint process_packet(struct Packet *p) {\n    return p->len;\n}\n",
    )
    .unwrap();
    fs::write(
        &cpp_path,
        "namespace gfx {\nclass Mesh {\npublic:\n    void upload(int vbo) {}\n};\n}\nint main() { return 0; }\n",
    )
    .unwrap();
    fs::write(
        &py_path,
        "LEARNING_RATE = 0.001  \nclass Trainer:   \n\tdef fit(self, epochs):   \n\t\treturn epochs\n",
    )
    .unwrap();

    let mut ws = Workspace::new();
    let (c_id, _) = ws.open_doc(&c_path).unwrap();
    let (cpp_id, _) = ws.open_doc(&cpp_path).unwrap();
    let (py_id, _) = ws.open_doc(&py_path).unwrap();

    let c_doc = ws.get(c_id).unwrap();
    let (c_lang, c_syms) =
        extract_symbols_for_document(c_doc.file_path.as_deref(), &c_doc.current_content);
    assert_eq!(c_lang, SourceLanguage::C);
    assert!(
        c_syms
            .iter()
            .any(|s| s.kind == SymbolKind::Macro && s.name == "BUF_SIZE")
    );
    assert!(
        c_syms
            .iter()
            .any(|s| s.kind == SymbolKind::Struct && s.name == "Packet")
    );
    assert!(
        c_syms
            .iter()
            .any(|s| s.kind == SymbolKind::Function && s.name == "process_packet")
    );

    let cpp_doc = ws.get(cpp_id).unwrap();
    let (cpp_lang, cpp_syms) =
        extract_symbols_for_document(cpp_doc.file_path.as_deref(), &cpp_doc.current_content);
    assert_eq!(cpp_lang, SourceLanguage::Cpp);
    assert!(
        cpp_syms
            .iter()
            .any(|s| s.kind == SymbolKind::Namespace && s.name == "gfx")
    );
    assert!(
        cpp_syms
            .iter()
            .any(|s| s.kind == SymbolKind::Class && s.name == "Mesh")
    );
    assert!(
        cpp_syms
            .iter()
            .any(|s| s.kind == SymbolKind::Method && s.name == "Mesh::upload")
    );

    let py_doc = ws.get_mut(py_id).unwrap();
    let (py_lang, py_syms) =
        extract_symbols_for_document(py_doc.file_path.as_deref(), &py_doc.current_content);
    assert_eq!(py_lang, SourceLanguage::Python);
    assert!(
        py_syms
            .iter()
            .any(|s| s.kind == SymbolKind::Constant && s.name == "LEARNING_RATE")
    );
    assert!(
        py_syms
            .iter()
            .any(|s| s.kind == SymbolKind::Class && s.name == "Trainer")
    );
    assert!(
        py_syms
            .iter()
            .any(|s| s.kind == SymbolKind::Method && s.name == "Trainer.fit")
    );

    let formatted = format_python_code(&py_doc.current_content);
    assert!(
        formatted.contains("\n        def fit(self, epochs):\n                return epochs\n")
    );
}
