use keyhold::{Game, NullInstrumentation};

#[test]
fn requires_key_by_default_and_is_deterministic() {
    let mut g1 = Game::new(7);
    let mut g2 = Game::new(7);
    let mut n1 = NullInstrumentation::new();
    let mut n2 = NullInstrumentation::new();

    for cmd in ["go hall", "go vault", "open vault_chest"] {
        let o1 = g1.step(cmd, &mut n1);
        let o2 = g2.step(cmd, &mut n2);
        assert_eq!(o1.message, o2.message);
        assert_eq!(o1.state, o2.state);
    }
    assert!(
        !g1.state()["chests"]["vault_chest"]["opened"]
            .as_bool()
            .unwrap()
    );

    // Now pick up the brass_key and open
    g1.step("go hall", &mut n1);
    g1.step("take brass_key", &mut n1);
    g1.step("go vault", &mut n1);
    let out = g1.step("open vault_chest", &mut n1);
    assert!(out.message.contains("Opened vault_chest"));
    assert!(
        out.state["chests"]["vault_chest"]["opened"]
            .as_bool()
            .unwrap()
    );
}

#[test]
fn unknown_command_does_not_mutate_world() {
    let mut g = Game::new(42);
    let mut n = NullInstrumentation::new();
    let before = g.state();
    let out = g.step("fly moon", &mut n);
    assert!(out.message.contains("Unknown command"));
    assert_eq!(out.state["room"], before["room"]);
    assert_eq!(out.state["inventory"], before["inventory"]);
}
