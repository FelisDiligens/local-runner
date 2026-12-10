use std::{collections::HashMap, sync::Mutex};

use crate::*;

// Setting environment variables is not thread-safe on Unix and Linux.
static ENV_MUTEX: Mutex<()> = Mutex::new(());

#[test]
fn test_expand_env_vars() {
    let _m = ENV_MUTEX.lock();
    unsafe {
        env::set_var("MY_VAR1", "hello");
        let result = utils::expand_env_vars("${MY_VAR1} world");
        env::remove_var("MY_VAR1");
        assert_eq!(result, "hello world");
    }
}

#[test]
fn test_expand_env_vars_unset() {
    let _m = ENV_MUTEX.lock();
    unsafe {
        env::remove_var("MY_VAR2");
        let result = utils::expand_env_vars("${MY_VAR2} world");
        assert_eq!(result, " world");
    }
}

#[test]
fn test_expand_env_vars_invalid_no_closing_braket() {
    let result = utils::expand_env_vars("${MY_VAR world");
    assert_eq!(result, "${MY_VAR world");
}

#[test]
fn test_expand_env_vars_invalid_spaces() {
    let result = utils::expand_env_vars("${MY_VAR world}");
    assert_eq!(result, "${MY_VAR world}");
}

#[test]
fn test_expand_env_vars_remove_escape_backslash() {
    let result = utils::expand_env_vars(r"\$MY_VAR world");
    assert_eq!(result, "$MY_VAR world");
}

#[test]
fn test_expand_env_vars_ignore_double_backslash() {
    let _m = ENV_MUTEX.lock();
    unsafe {
        env::set_var("MY_VAR3", "hello");
        let result = utils::expand_env_vars(r"\\$MY_VAR3 world");
        env::remove_var("MY_VAR3");
        assert_eq!(result, r"\hello world");
    }
}

#[test]
fn test_subst_vars() {
    let mut vars = HashMap::new();
    vars.insert("greeting".to_string(), "hello".to_string());

    assert_eq!(
        utils::substitute_global_vars(r"{{ greeting }} world", &vars),
        "hello world"
    );
    assert_eq!(
        utils::substitute_global_vars(r"{{greeting}} world", &vars),
        "hello world"
    );
}

#[test]
fn test_subst_vars_invalid() {
    let mut vars = HashMap::new();
    vars.insert("greeting".to_string(), "hello".to_string());

    assert_eq!(
        utils::substitute_global_vars(r"{{ greet ing }} world", &vars),
        "{{ greet ing }} world"
    );
    assert_eq!(
        utils::substitute_global_vars(r"{{greeting world", &vars),
        "{{greeting world"
    );
}

#[test]
fn test_subst_vars_non_existant() {
    let vars = HashMap::new();

    assert_eq!(
        utils::substitute_global_vars(r"{{ greeting }} world", &vars),
        "{{ greeting }} world"
    );
    assert_eq!(
        utils::substitute_global_vars(r"{{greeting}} world", &vars),
        "{{greeting}} world"
    );
}

#[test]
fn test_subst_vars_strings() {
    let mut vars = HashMap::new();
    vars.insert("greeting".to_string(), "hello".to_string());

    assert_eq!(
        utils::substitute_global_vars(r"{{ '{{' }} greeting {{ '}}' }} world", &vars),
        "{{ greeting }} world"
    );
    assert_eq!(
        utils::substitute_global_vars("{{\"{{\"}} greeting {{\"}}\"}} world", &vars),
        "{{ greeting }} world"
    );
}

#[test]
fn test_tab_complete_unique_command_gets_trailing_space() {
    let services: Vec<String> = vec![];
    assert_eq!(tui::complete("r", &services), Some("restart ".to_string()));
    assert_eq!(tui::complete("star", &services), Some("start ".to_string()));
    assert_eq!(tui::complete("sh", &services), Some("shutdown ".to_string()));
}

#[test]
fn test_tab_complete_common_prefix_or_bell() {
    let services: Vec<String> = vec![];
    // start/stop/status/shutdown share only "s", so no progress -> None (bell):
    assert_eq!(tui::complete("s", &services), None);
    // start/stop/status share "st", no progress beyond what's typed:
    assert_eq!(tui::complete("st", &services), None);
    // empty input completes to the empty common prefix -> None (bell):
    assert_eq!(tui::complete("", &services), None);
    // unknown command word -> None (bell):
    assert_eq!(tui::complete("zz", &services), None);
}

#[test]
fn test_tab_complete_service_names() {
    let services: Vec<String> = vec![
        "hello-world".to_string(),
        "helper".to_string(),
        "health".to_string(),
        "wait-blocking".to_string(),
    ];
    // unique match completes the full name without trailing space:
    assert_eq!(
        tui::complete("start wait", &services),
        Some("start wait-blocking".to_string())
    );
    // multiple matches complete to the longest common prefix:
    assert_eq!(
        tui::complete("start h", &services),
        Some("start he".to_string())
    );
    // tags are not completed:
    assert_eq!(tui::complete("start @", &services), None);
    // commands without a service argument don't complete a second word:
    assert_eq!(tui::complete("status x", &services), None);
    // no matching service -> None (bell):
    assert_eq!(tui::complete("stop zzz", &services), None);
}

fn app_with(input: &str) -> tui::App {
    let mut app = tui::App::new(vec![]);
    app.input = input.to_string();
    app.cursor = app.input.len();
    app
}

#[test]
fn test_cursor_left_right_and_home_end() {
    let mut app = app_with("abc");
    app.cursor_left();
    assert_eq!(app.cursor, 2);
    app.cursor_left();
    app.cursor_left();
    app.cursor_left(); // already at start
    assert_eq!(app.cursor, 0);
    app.cursor_home();
    assert_eq!(app.cursor, 0);
    app.cursor_end();
    assert_eq!(app.cursor, 3);
    app.cursor_right(); // already at end
    assert_eq!(app.cursor, 3);
}

#[test]
fn test_insert_and_backspace_at_cursor() {
    let mut app = app_with("ac");
    app.cursor_home();
    app.insert_char('b');
    assert_eq!(app.input, "bac");
    assert_eq!(app.cursor, 1);
    app.backspace();
    assert_eq!(app.input, "ac");
    assert_eq!(app.cursor, 0);
    app.backspace(); // nothing before cursor
    assert_eq!(app.input, "ac");
    app.delete_char();
    assert_eq!(app.input, "c");
}

#[test]
fn test_word_movement() {
    let mut app = app_with("start hello-world");
    app.word_left();
    assert_eq!(&app.input[..app.cursor], "start ");
    app.word_left();
    assert_eq!(app.cursor, 0);
    app.word_right();
    assert_eq!(&app.input[..app.cursor], "start");
    app.word_right();
    assert_eq!(&app.input[..app.cursor], "start hello-world");
}

#[test]
fn test_delete_word_back_and_delete_to_start() {
    let mut app = app_with("start hello-world");
    app.delete_word_back();
    assert_eq!(app.input, "start ");
    assert_eq!(app.cursor, 6);
    app.delete_word_back();
    assert_eq!(app.input, "");
    app.input = "abc def".to_string();
    app.cursor = 4; // after "abc " (the space is byte 3)
    app.delete_to_start();
    assert_eq!(app.input, "def");
    assert_eq!(app.cursor, 0);
}

#[test]
fn test_cursor_multibyte_char_boundaries() {
    let mut app = app_with("héllo"); // é is 2 bytes
    app.cursor_left();
    assert_eq!(app.cursor, "héllo".len() - 1);
    app.cursor_left();
    assert_eq!(&app.input[..app.cursor], "hél");
    app.insert_char('x');
    assert_eq!(app.input, "hélxlo");
    app.backspace();
    assert_eq!(app.input, "héllo");
}

fn test_service(name: &str) -> config::Service {
    config::Service {
        name: name.to_string(),
        cmd: Some(config::Command::String("echo hi".to_string())),
        pwd: None,
        cond: None,
        env: None,
        required: None,
        restart: None,
        wait: None,
        create_window: None,
        state: None,
        tags: None,
        depends: None,
    }
}

fn test_config() -> config::Config {
    config::Config {
        wait: None,
        services: vec![],
        hooks: None,
        env: None,
        vars: None,
        extends: None,
        use_taskkill: None,
        disable_env_interpolation: None,
        disable_var_substitution: None,
    }
}

#[test]
fn test_merge_hashmaps_child_wins() {
    let mut child = test_config();
    let mut base = test_config();
    child
        .env
        .get_or_insert_with(HashMap::new)
        .insert("A".to_string(), "child".to_string());
    child
        .env
        .get_or_insert_with(HashMap::new)
        .insert("B".to_string(), "child".to_string());
    base.env = Some(HashMap::from([
        ("A".to_string(), "base".to_string()),
        ("C".to_string(), "base".to_string()),
    ]));
    base.vars = Some(HashMap::from([("v".to_string(), "base".to_string())]));

    child.merge_over(base);

    let env = child.env.unwrap();
    assert_eq!(env.get("A").unwrap(), "child");
    assert_eq!(env.get("B").unwrap(), "child");
    assert_eq!(env.get("C").unwrap(), "base");
    assert_eq!(child.vars.unwrap().get("v").unwrap(), "base");
}

#[test]
fn test_merge_services_by_name_keeps_base_position() {
    let mut child = test_config();
    let mut base = test_config();
    base.services = vec![test_service("a"), test_service("b")];
    let mut child_b = test_service("b");
    child_b.wait = Some(123);
    child.services = vec![child_b, test_service("c")];

    child.merge_over(base);

    let names: Vec<&str> = child.services.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["a", "b", "c"]);
    // merged service kept base position and got the child's field
    assert_eq!(child.services[1].wait, Some(123));
    // untouched service inherited nothing
    assert_eq!(child.services[0].wait, None);
}

#[test]
fn test_merge_service_tags_and_depends_deduplicated() {
    let mut child = test_service("s");
    let mut base = test_service("s");
    base.tags = Some(vec!["x".to_string(), "y".to_string()]);
    base.depends = Some(vec!["d1".to_string()]);
    child.tags = Some(vec!["y".to_string(), "z".to_string()]);
    child.depends = Some(vec!["d2".to_string(), "d1".to_string()]);

    child.merge_over(base);

    // base entries first, then child-only entries, deduplicated
    assert_eq!(child.tags.unwrap(), ["x", "y", "z"]);
    assert_eq!(child.depends.unwrap(), ["d1", "d2"]);
}

#[test]
fn test_merge_service_scalar_fields_child_wins() {
    let mut child = test_service("s");
    let mut base = test_service("s");
    base.wait = Some(1000);
    base.required = Some(true);
    child.wait = Some(5);

    child.merge_over(base);

    assert_eq!(child.wait, Some(5));
    assert_eq!(child.required, Some(true));
}

#[test]
fn test_load_config_extends_merges_and_resolves_relative_path() {
    let dir = env::temp_dir().join(format!("local-runner-test-{}", std::process::id()));
    let subdir = dir.join("sub");
    fs::create_dir_all(&subdir).unwrap();
    fs::write(
        dir.join("base.toml"),
        r#"
wait = 500
vars = { "a" = "base", "b" = "base" }
[[services]]
name = "svc"
cmd = "echo base"
tags = ["t1"]
"#,
    )
    .unwrap();
    // child lives in a subdirectory; extends is relative to the child's own path
    fs::write(
        subdir.join("child.toml"),
        r#"
extends = "../base.toml"
vars = { "b" = "child" }
[[services]]
name = "svc"
cmd = "echo child"
tags = ["t2"]
"#,
    )
    .unwrap();

    let config = config::load_config(subdir.join("child.toml").to_str().unwrap()).unwrap();

    assert_eq!(config.wait, Some(500));
    assert_eq!(config.vars.as_ref().unwrap().get("a").unwrap(), "base");
    assert_eq!(config.vars.as_ref().unwrap().get("b").unwrap(), "child");
    assert_eq!(config.services.len(), 1);
    assert_eq!(
        config.services[0].cmd.as_ref().unwrap().parse().unwrap(),
        vec!["echo", "child"]
    );
    assert_eq!(config.services[0].tags.as_ref().unwrap(), &["t1", "t2"]);
    // extends is consumed by the loader
    assert!(config.extends.is_none());

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn test_load_config_cyclic_extends_errors() {
    let dir = env::temp_dir().join(format!("local-runner-test-cyclic-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("a.toml"), "extends = \"b.toml\"\n").unwrap();
    fs::write(dir.join("b.toml"), "extends = \"a.toml\"\n").unwrap();

    let result = config::load_config(dir.join("a.toml").to_str().unwrap());
    assert!(matches!(
        result,
        Err(error::ConfigError::CyclicExtends(_))
    ));

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn test_merge_bool_flags_explicit_false_in_child_wins() {
    let mut child = test_config();
    let mut base = test_config();
    base.use_taskkill = Some(true);
    base.disable_env_interpolation = Some(true);
    child.use_taskkill = Some(false);

    child.merge_over(base);

    assert_eq!(child.use_taskkill, Some(false));
    assert_eq!(child.disable_env_interpolation, Some(true));
}

#[test]
fn test_merge_service_without_cmd_inherits_base_cmd() {
    let mut child = test_service("s");
    child.cmd = None;
    let mut base = test_service("s");
    base.cmd = Some(config::Command::String("echo base".to_string()));
    child
        .env
        .get_or_insert_with(HashMap::new)
        .insert("K".to_string(), "v".to_string());

    child.merge_over(base);

    assert_eq!(child.cmd.unwrap().parse().unwrap(), vec!["echo", "base"]);
    assert_eq!(child.env.unwrap().get("K").unwrap(), "v");
}

#[test]
fn test_load_config_service_without_cmd_anywhere_errors() {
    let dir = env::temp_dir().join(format!("local-runner-test-nocmd-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("base.toml"),
        "[[services]]\nname = \"svc\"\ncmd = \"echo base\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("child.toml"),
        "extends = \"base.toml\"\n[[services]]\nname = \"other\"\n",
    )
    .unwrap();

    let result = config::load_config(dir.join("child.toml").to_str().unwrap());

    assert!(matches!(
        result,
        Err(error::ConfigError::MissingCommand(name)) if name == "other"
    ));

    fs::remove_dir_all(&dir).unwrap();
}
