use super::*;
use crate::people::{Parcel, People, Word};
use crate::pilot::unix;
use crate::story::Told as StoryTold;

const MARK: Id = [7; 32];

/// A pilot with one computer, who changed his game as he likes.
struct Me {
    pc: Key,
    story: Story,
}

impl Me {
    fn new(name: &str) -> Me {
        let (pc, master) = [0; 2].map(|_| Key::from_seed(&random().unwrap())).into();
        let deed = Deed::Register {
            name: name.into(),
            master: master.id(),
            recovery: false,
        };
        let s = Step::new(&MARK, pc.id(), [0; 32], deed, &[&master, &pc], None);
        let story = Story::new(MARK, 0, &[s], None, unix()).unwrap().0;
        Me { pc, story }
    }

    fn does(&mut self, d: SquadDeed, gate: Option<&Key>) -> Hash {
        let last = self.story.face().last;
        let id = self.pc.id();
        let s = Step::new(
            &MARK,
            id,
            last,
            Deed::Squad(d),
            gate.as_slice(),
            Some(&self.pc),
        );
        self.story.add(&s, unix()).unwrap();
        s.link()
    }

    fn create(&mut self, gate: &Key) -> Hash {
        let d = SquadDeed::Create {
            name: "Aces".into(),
            salt: [1; 16],
            gate: gate.id(),
        };
        self.does(d, None)
    }

    fn join(&mut self, squad: Hash, gate: &Key) -> Hash {
        let d = SquadDeed::Join {
            squad,
            gate: gate.id(),
        };
        self.does(d, Some(gate))
    }

    fn told(&self) -> StoryTold {
        self.story.told()
    }
}

fn key(n: u8) -> Key {
    Key::from_seed(&[n; 32])
}

fn all_of(order: &[&Me]) -> People {
    let mut p = People::new();
    for m in order {
        p.bring(&Parcel::only(m.told()), Word::None, unix())
            .unwrap();
    }
    p
}

/// In whatever order the pilots come.
#[test]
fn everybody_works_out_the_same() {
    let (mut a, mut b, mut c, mut d) = (Me::new("A"), Me::new("B"), Me::new("C"), Me::new("D"));
    let (old, new) = (key(1), key(2));
    let squad = a.create(&old);
    b.join(squad, &old);
    let came = c.join(squad, &old);
    d.join(squad, &old);
    let change = |right| SquadDeed::Password {
        squad,
        right,
        salt: [2; 16],
        gate: new.id(),
    };
    let kick = |right, who: &Me, join| SquadDeed::Kick {
        squad,
        right,
        pilot: who.pc.id(),
        join,
    };
    a.does(kick(squad, &c, came), None);
    a.does(change(squad), None);
    let given = a.does(
        SquadDeed::Grant {
            squad,
            right: squad,
            to: b.pc.id(),
        },
        None,
    );
    // The one before has nothing to say any more, nor has anybody else.
    a.does(kick(squad, &d, d.story.face().last), None);
    c.does(kick(given, &d, d.story.face().last), None);
    for order in [
        [&a, &b, &c, &d],
        [&d, &c, &b, &a],
        [&b, &d, &a, &c],
        [&c, &a, &d, &b],
    ] {
        let p = all_of(&order);
        let s = p.squads.named("aces").expect("it exists");
        assert_eq!((s.owner, s.right, s.gate), (b.pc.id(), given, new.id()));
        let mut who: Vec<_> = s.members.keys().map(|k| p.shown(k).unwrap()).collect();
        who.sort();
        assert_eq!(who, ["A", "B", "D"]);
    }
    // Kicked, and the password changed after that: the old one is no use to
    // him, whatever his game does.
    c.join(squad, &old);
    let is_in = |c: &Me| all_of(&[&a, &b, c, &d]).squad_of(&c.pc.id()).is_some();
    assert!(!is_in(&c));
    c.join(squad, &new);
    assert!(is_in(&c));
    // Its owner is gone: so is the squad.
    b.does(SquadDeed::Leave, None);
    assert!(all_of(&[&a, &b, &c, &d]).squads.named("aces").is_none());
}

#[test]
fn nobody_joins_without_the_key() {
    let (mut a, mut b) = (Me::new("A"), Me::new("B"));
    let squad = a.create(&key(1));
    // Another key than the squad's; or its key without having it.
    b.join(squad, &key(9));
    assert!(all_of(&[&a, &b]).squad_of(&b.pc.id()).is_none());
    let d = SquadDeed::Join {
        squad,
        gate: key(1).id(),
    };
    let last = b.story.face().last;
    let s = Step::new(
        &MARK,
        b.pc.id(),
        last,
        Deed::Squad(d),
        &[&key(9)],
        Some(&b.pc),
    );
    assert!(b.story.add(&s, unix()).is_err());
}

/// Two groups with an "Aces" each.
#[test]
fn two_of_one_name() {
    let (mut a, mut b) = (Me::new("A"), Me::new("B"));
    let one = a.create(&key(1));
    b.create(&key(2));
    let p = all_of(&[&a, &b]);
    assert_eq!(p.squads.named("ACES").unwrap().id, one);
    assert_eq!(p.squad_name(&b.pc.id()).unwrap(), "Aces~2");
    assert_eq!(p.squads.named("aces~2").unwrap().owner, b.pc.id());
}

#[test]
fn commands_are_read() {
    assert_eq!(rest("?squadjoin=The Aces:a b"), "The Aces:a b");
    assert_eq!(rest(" ?squadkick Mad Max "), "Mad Max");
    assert_eq!(rest("?squad"), "");
    assert!(is_command("?squad") && is_command("?squadgrant") && !is_command("?squads"));
    for (n, good) in [
        ("The Aces", true),
        ("a:b", false),
        ("#x", false),
        ("Aces~2", false),
    ] {
        assert_eq!(good_name(n).is_ok(), good, "{n}");
    }
    assert!(good_name(&"x".repeat(24)).is_err());
}
