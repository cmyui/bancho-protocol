// Benchmark suite for bancho-protocol serialization/deserialization.
//
// Run benchmarks:
//   cargo bench
//
// Save baseline for comparison:
//   cargo bench -- --save-baseline before-optimizations
//
// Compare against baseline:
//   cargo bench -- --baseline before-optimizations
//
// Profile with flamegraph (requires `cargo install flamegraph`):
//   cargo flamegraph --bench serde_benchmarks -- --bench "ScoreFrame"
//
// Profile with samply (requires `cargo install samply`):
//   samply record cargo bench -- --bench "ScoreFrame" --profile-time 5
//
// Profile with Instruments.app (macOS):
//   cargo instruments --bench serde_benchmarks -t time -- --bench "ScoreFrame" --profile-time 10

use criterion::{black_box, criterion_group, criterion_main, Criterion};

use bancho_protocol::concat_messages;
use bancho_protocol::messages::server;
use bancho_protocol::messages::{MessageArgs, MessageHeader};
use bancho_protocol::serde::byte_sized::ByteSized;
use bancho_protocol::serde::osu_types::PrefixedVec;
use bancho_protocol::serde::uleb128::v32;
use bancho_protocol::serde::{BinaryDeserialize, BinaryReader, BinarySerialize, BinaryWriter};
use bancho_protocol::structures::*;

// --- Factory functions for realistic test data ---

fn make_score_frame() -> ScoreFrame {
    ScoreFrame {
        time: 45000,
        slot_id: 3,
        num300: 150,
        num100: 25,
        num50: 5,
        num_geki: 30,
        num_katu: 10,
        misses: 2,
        total_score: 1_250_000,
        current_combo: 312,
        max_combo: 450,
        perfect: false,
        current_hp: 195,
        tag_byte: 0,
        score_v2: false,
        combo_portion: None,
        bonus_portion: None,
    }
}

fn make_score_frame_v2() -> ScoreFrame {
    ScoreFrame {
        score_v2: true,
        combo_portion: Some(0.85),
        bonus_portion: Some(0.15),
        ..make_score_frame()
    }
}

fn make_replay_frame() -> ReplayFrame {
    ReplayFrame {
        button_state: ButtonState::M1 | ButtonState::K1,
        taiko_byte: 0,
        x: 256.5,
        y: 192.3,
        time: 45000,
    }
}

fn make_replay_bundle(frame_count: usize) -> ReplayFrameBundle {
    let frames: Vec<ReplayFrame> = (0..frame_count)
        .map(|i| ReplayFrame {
            button_state: ButtonState::from_bits_retain((i % 31) as u8),
            taiko_byte: 0,
            x: 256.0 + (i as f32) * 0.1,
            y: 192.0 + (i as f32) * 0.05,
            time: (i * 16) as i32,
        })
        .collect();
    ReplayFrameBundle {
        extra: 0,
        frames: PrefixedVec::from(frames),
        action: ReplayAction::Standard,
        score_frame: make_score_frame(),
        sequence: 42,
    }
}

fn make_irc_message() -> IrcMessage<'static> {
    IrcMessage {
        sender: "cookiezi",
        text: "nice play! gg wp",
        recipient: "#osu",
        sender_id: 4787150,
    }
}

fn make_empty_match() -> Match<'static> {
    Match {
        id: 42,
        in_progress: false,
        powerplay: false,
        mods: Mods::None,
        name: "osu! multi",
        password: "",
        beatmap_name: "Inferno [Extreme]",
        beatmap_id: 123456,
        beatmap_md5: "a1b2c3d4e5f67890abcdef1234567890",
        slots: [MatchSlot::default(); 16],
        host: 1000,
        mode: Mode::Standard,
        win_condition: WinCondition::Score,
        team_type: MatchTeamType::HeadToHead,
        freemod_enabled: false,
        freemods: None,
        random_seed: 12345,
    }
}

fn make_full_match() -> Match<'static> {
    let mut slots = [MatchSlot::default(); 16];
    for i in 0..16 {
        slots[i] = MatchSlot {
            status: SlotStatus::Ready,
            team: if i % 2 == 0 {
                MatchTeam::Red
            } else {
                MatchTeam::Blue
            },
            user_id: 1000 + i as i32,
        };
    }
    let mut freemods = [Mods::None; 16];
    for i in 0..16 {
        freemods[i] = Mods::from_bits_retain(1 << (i % 10));
    }
    Match {
        id: 42,
        in_progress: true,
        powerplay: false,
        mods: Mods::Hidden | Mods::Doubletime,
        name: "osu! multiplayer [HD|DT]",
        password: "secret",
        beatmap_name: "kani do luck - Supernova [Extreme]",
        beatmap_id: 2847593,
        beatmap_md5: "a1b2c3d4e5f67890abcdef1234567890",
        slots,
        host: 1000,
        mode: Mode::Standard,
        win_condition: WinCondition::Score,
        team_type: MatchTeamType::Vs,
        freemod_enabled: true,
        freemods: Some(freemods),
        random_seed: 42069,
    }
}

fn make_user_action() -> UserAction<'static> {
    UserAction {
        action: Action::Playing,
        info_text: "Sunglow [Insane] +HDDT",
        beatmap_md5: "a1b2c3d4e5f67890abcdef1234567890",
        mods: Mods::Hidden | Mods::Doubletime,
        mode: Mode::Standard,
        beatmap_id: 2847593,
    }
}

// --- Benchmark groups ---

fn bench_primitives(c: &mut Criterion) {
    let mut group = c.benchmark_group("primitives");

    // Serialization
    group.bench_function("u8/ser", |b| {
        let v = 42u8;
        b.iter(|| black_box(&v).serialize())
    });
    group.bench_function("u16/ser", |b| {
        let v = 1234u16;
        b.iter(|| black_box(&v).serialize())
    });
    group.bench_function("u32/ser", |b| {
        let v = 123456u32;
        b.iter(|| black_box(&v).serialize())
    });
    group.bench_function("i32/ser", |b| {
        let v = -100000i32;
        b.iter(|| black_box(&v).serialize())
    });
    group.bench_function("f32/ser", |b| {
        let v = 3.14f32;
        b.iter(|| black_box(&v).serialize())
    });
    group.bench_function("bool/ser", |b| {
        let v = true;
        b.iter(|| black_box(&v).serialize())
    });

    // Deserialization
    let u8_bytes = 42u8.serialize();
    let u16_bytes = 1234u16.serialize();
    let u32_bytes = 123456u32.serialize();
    let i32_bytes = (-100000i32).serialize();
    let f32_bytes = 3.14f32.serialize();
    let bool_bytes = true.serialize();

    group.bench_function("u8/deser", |b| {
        b.iter(|| u8::deserialize(black_box(&u8_bytes)))
    });
    group.bench_function("u16/deser", |b| {
        b.iter(|| u16::deserialize(black_box(&u16_bytes)))
    });
    group.bench_function("u32/deser", |b| {
        b.iter(|| u32::deserialize(black_box(&u32_bytes)))
    });
    group.bench_function("i32/deser", |b| {
        b.iter(|| i32::deserialize(black_box(&i32_bytes)))
    });
    group.bench_function("f32/deser", |b| {
        b.iter(|| f32::deserialize(black_box(&f32_bytes)))
    });
    group.bench_function("bool/deser", |b| {
        b.iter(|| bool::deserialize(black_box(&bool_bytes)))
    });

    group.finish();
}

fn bench_strings(c: &mut Criterion) {
    let mut group = c.benchmark_group("strings");

    let empty = String::new();
    let short = String::from("hello");
    let medium = String::from("typical_username_here!!");
    let long = "x".repeat(256);

    // Serialization (via String, which delegates to str::write_to)
    group.bench_function("empty/ser", |b| {
        b.iter(|| black_box(&empty).serialize())
    });
    group.bench_function("5B/ser", |b| {
        b.iter(|| black_box(&short).serialize())
    });
    group.bench_function("22B/ser", |b| {
        b.iter(|| black_box(&medium).serialize())
    });
    group.bench_function("256B/ser", |b| {
        b.iter(|| black_box(&long).serialize())
    });

    // Deserialization
    let empty_bytes = empty.serialize();
    let short_bytes = short.serialize();
    let medium_bytes = medium.serialize();
    let long_bytes = long.serialize();

    group.bench_function("empty/deser", |b| {
        b.iter(|| <&str>::deserialize(black_box(&empty_bytes)))
    });
    group.bench_function("5B/deser", |b| {
        b.iter(|| <&str>::deserialize(black_box(&short_bytes)))
    });
    group.bench_function("22B/deser", |b| {
        b.iter(|| <&str>::deserialize(black_box(&medium_bytes)))
    });
    group.bench_function("256B/deser", |b| {
        b.iter(|| <&str>::deserialize(black_box(&long_bytes)))
    });

    group.finish();
}

fn bench_uleb128(c: &mut Criterion) {
    let mut group = c.benchmark_group("uleb128");

    let v1 = v32(42);
    let v2 = v32(300);
    let v5 = v32(u32::MAX);

    // Encode
    group.bench_function("1B/ser", |b| {
        b.iter(|| black_box(&v1).serialize())
    });
    group.bench_function("2B/ser", |b| {
        b.iter(|| black_box(&v2).serialize())
    });
    group.bench_function("5B/ser", |b| {
        b.iter(|| black_box(&v5).serialize())
    });

    // Decode
    let v1_bytes = v1.serialize();
    let v2_bytes = v2.serialize();
    let v5_bytes = v5.serialize();

    group.bench_function("1B/deser", |b| {
        b.iter(|| v32::deserialize(black_box(&v1_bytes)))
    });
    group.bench_function("2B/deser", |b| {
        b.iter(|| v32::deserialize(black_box(&v2_bytes)))
    });
    group.bench_function("5B/deser", |b| {
        b.iter(|| v32::deserialize(black_box(&v5_bytes)))
    });

    // byte_size
    group.bench_function("1B/byte_size", |b| {
        b.iter(|| black_box(&v1).byte_size())
    });
    group.bench_function("2B/byte_size", |b| {
        b.iter(|| black_box(&v2).byte_size())
    });
    group.bench_function("5B/byte_size", |b| {
        b.iter(|| black_box(&v5).byte_size())
    });

    group.finish();
}

fn bench_byte_sized(c: &mut Criterion) {
    let mut group = c.benchmark_group("byte_sized");

    let score_frame = make_score_frame();
    let score_frame_v2 = make_score_frame_v2();
    let irc_msg = make_irc_message();
    let empty_match = make_empty_match();
    let full_match = make_full_match();
    let empty_slots: [MatchSlot; 16] = [MatchSlot::default(); 16];
    let bundle_10 = make_replay_bundle(10);

    group.bench_function("ScoreFrame", |b| {
        b.iter(|| black_box(&score_frame).byte_size())
    });
    group.bench_function("ScoreFrame_v2", |b| {
        b.iter(|| black_box(&score_frame_v2).byte_size())
    });
    group.bench_function("IrcMessage", |b| {
        b.iter(|| black_box(&irc_msg).byte_size())
    });
    group.bench_function("Match_empty", |b| {
        b.iter(|| black_box(&empty_match).byte_size())
    });
    group.bench_function("Match_full", |b| {
        b.iter(|| black_box(&full_match).byte_size())
    });
    group.bench_function("MatchSlots_16_empty", |b| {
        b.iter(|| black_box(&empty_slots).byte_size())
    });
    group.bench_function("ReplayBundle_10", |b| {
        b.iter(|| black_box(&bundle_10).byte_size())
    });

    group.finish();
}

fn bench_small_messages(c: &mut Criterion) {
    let mut group = c.benchmark_group("small_messages");

    // Pong: header only (7 bytes total)
    let pong = server::Pong;
    group.bench_function("Pong/ser", |b| {
        b.iter(|| black_box(&pong).as_message().serialize())
    });

    // LoginResult: header + i32 (11 bytes total)
    let login = server::LoginResult { user_id: 999 };
    group.bench_function("LoginResult/ser", |b| {
        b.iter(|| black_box(&login).as_message().serialize())
    });

    // MessageHeader deserialization (7 bytes)
    let header_bytes: [u8; 7] = [
        0x05, 0x00, // LoginResult
        0x00, // compress = false
        0x04, 0x00, 0x00, 0x00, // args_len = 4
    ];
    group.bench_function("MessageHeader/deser", |b| {
        b.iter(|| MessageHeader::deserialize(black_box(&header_bytes)))
    });

    group.finish();
}

fn bench_medium_messages(c: &mut Criterion) {
    let mut group = c.benchmark_group("medium_messages");

    // UserPresence (~26B payload)
    let presence = server::UserPresence::new(
        4787150,
        "cookiezi",
        9,
        Country::default(),
        Mode::Standard,
        Privileges::Player,
        35.0,
        139.0,
    );
    group.bench_function("UserPresence/ser", |b| {
        b.iter(|| black_box(&presence).as_message().serialize())
    });

    // ChatMessage
    let irc_msg = make_irc_message();
    let chat = server::ChatMessage(&irc_msg);
    group.bench_function("ChatMessage/ser", |b| {
        b.iter(|| black_box(&chat).as_message().serialize())
    });

    // ScoreFrame (~29B)
    let score_frame = make_score_frame();
    group.bench_function("ScoreFrame/ser", |b| {
        b.iter(|| black_box(&score_frame).serialize())
    });
    let sf_bytes = score_frame.serialize();
    group.bench_function("ScoreFrame/deser", |b| {
        b.iter(|| ScoreFrame::deserialize(black_box(&sf_bytes)))
    });

    // ScoreFrame with ScoreV2 (~45B)
    let score_frame_v2 = make_score_frame_v2();
    group.bench_function("ScoreFrame_v2/ser", |b| {
        b.iter(|| black_box(&score_frame_v2).serialize())
    });
    let sfv2_bytes = score_frame_v2.serialize();
    group.bench_function("ScoreFrame_v2/deser", |b| {
        b.iter(|| ScoreFrame::deserialize(black_box(&sfv2_bytes)))
    });

    // IrcMessage
    group.bench_function("IrcMessage/ser", |b| {
        b.iter(|| black_box(&irc_msg).serialize())
    });
    let irc_bytes = irc_msg.serialize();
    group.bench_function("IrcMessage/deser", |b| {
        b.iter(|| IrcMessage::deserialize(black_box(&irc_bytes)))
    });

    // UserAction
    let action = make_user_action();
    group.bench_function("UserAction/ser", |b| {
        b.iter(|| black_box(&action).serialize())
    });
    let action_bytes = action.serialize();
    group.bench_function("UserAction/deser", |b| {
        b.iter(|| UserAction::deserialize(black_box(&action_bytes)))
    });

    // ReplayFrame (14 bytes)
    let replay_frame = make_replay_frame();
    group.bench_function("ReplayFrame/ser", |b| {
        b.iter(|| black_box(&replay_frame).serialize())
    });
    let rf_bytes = replay_frame.serialize();
    group.bench_function("ReplayFrame/deser", |b| {
        b.iter(|| ReplayFrame::deserialize(black_box(&rf_bytes)))
    });

    group.finish();
}

fn bench_large_messages(c: &mut Criterion) {
    let mut group = c.benchmark_group("large_messages");

    // Match with empty slots
    let empty_match = make_empty_match();
    group.bench_function("Match_empty/ser", |b| {
        b.iter(|| black_box(&empty_match).serialize())
    });
    let em_bytes = empty_match.serialize();
    group.bench_function("Match_empty/deser", |b| {
        b.iter(|| Match::deserialize(black_box(&em_bytes)))
    });

    // Match with 16 full slots + freemod
    let full_match = make_full_match();
    group.bench_function("Match_full/ser", |b| {
        b.iter(|| black_box(&full_match).serialize())
    });
    let fm_bytes = full_match.serialize();
    group.bench_function("Match_full/deser", |b| {
        b.iter(|| Match::deserialize(black_box(&fm_bytes)))
    });

    // ReplayFrameBundle 10 frames
    let bundle_10 = make_replay_bundle(10);
    group.bench_function("ReplayBundle_10/ser", |b| {
        b.iter(|| black_box(&bundle_10).serialize())
    });
    let b10_bytes = bundle_10.serialize();
    group.bench_function("ReplayBundle_10/deser", |b| {
        b.iter(|| ReplayFrameBundle::deserialize(black_box(&b10_bytes)))
    });

    // ReplayFrameBundle 100 frames
    let bundle_100 = make_replay_bundle(100);
    group.bench_function("ReplayBundle_100/ser", |b| {
        b.iter(|| black_box(&bundle_100).serialize())
    });
    let b100_bytes = bundle_100.serialize();
    group.bench_function("ReplayBundle_100/deser", |b| {
        b.iter(|| ReplayFrameBundle::deserialize(black_box(&b100_bytes)))
    });

    // MatchSlots [16] with users
    let mut full_slots = [MatchSlot::default(); 16];
    for i in 0..16 {
        full_slots[i] = MatchSlot {
            status: SlotStatus::Ready,
            team: if i % 2 == 0 {
                MatchTeam::Red
            } else {
                MatchTeam::Blue
            },
            user_id: 1000 + i as i32,
        };
    }
    group.bench_function("MatchSlots_16_full/ser", |b| {
        b.iter(|| black_box(&full_slots).serialize())
    });
    let slots_bytes = full_slots.serialize();
    group.bench_function("MatchSlots_16_full/deser", |b| {
        b.iter(|| <[MatchSlot; 16]>::deserialize(black_box(&slots_bytes)))
    });

    group.finish();
}

fn bench_batch(c: &mut Criterion) {
    let mut group = c.benchmark_group("batch");

    group.bench_function("Pong_x10", |b| {
        b.iter(|| concat_messages![server::Pong; 10])
    });

    group.bench_function("Pong_x100", |b| {
        b.iter(|| concat_messages![server::Pong; 100])
    });

    let irc_msg = make_irc_message();
    group.bench_function("mixed_3msg", |b| {
        b.iter(|| {
            concat_messages!(
                server::Pong,
                server::LoginResult { user_id: 999 },
                server::ChatMessage(&irc_msg)
            )
        })
    });

    group.finish();
}

fn bench_roundtrip(c: &mut Criterion) {
    let mut group = c.benchmark_group("roundtrip");

    // MatchScoreUpdate: serialize full message, then parse header + ScoreFrame
    let score_frame = make_score_frame();
    let score_msg = server::MatchScoreUpdate(&score_frame);
    let score_msg_bytes = score_msg.as_message().serialize();
    group.bench_function("MatchScoreUpdate", |b| {
        b.iter(|| {
            let bytes = black_box(&score_msg_bytes);
            let mut reader = BinaryReader::from(bytes.as_slice());
            let _header = MessageHeader::read_from(&mut reader).unwrap();
            ScoreFrame::read_from(&mut reader).unwrap()
        })
    });

    // MatchUpdate (full): serialize full message, then parse header + Match
    let full_match = make_full_match();
    let match_msg = server::MatchUpdate(&full_match);
    let match_msg_bytes = match_msg.as_message().serialize();
    group.bench_function("MatchUpdate_full", |b| {
        b.iter(|| {
            let bytes = black_box(&match_msg_bytes);
            let mut reader = BinaryReader::from(bytes.as_slice());
            let _header = MessageHeader::read_from(&mut reader).unwrap();
            Match::read_from(&mut reader).unwrap()
        })
    });

    // SpectatorFrames: serialize full message, then parse header + ReplayFrameBundle
    let bundle = make_replay_bundle(60);
    let spec_msg = server::SpectatorFrames { frames: &bundle };
    let spec_msg_bytes = spec_msg.as_message().serialize();
    group.bench_function("SpectatorFrames_60", |b| {
        b.iter(|| {
            let bytes = black_box(&spec_msg_bytes);
            let mut reader = BinaryReader::from(bytes.as_slice());
            let _header = MessageHeader::read_from(&mut reader).unwrap();
            ReplayFrameBundle::read_from(&mut reader).unwrap()
        })
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_primitives,
    bench_strings,
    bench_uleb128,
    bench_byte_sized,
    bench_small_messages,
    bench_medium_messages,
    bench_large_messages,
    bench_batch,
    bench_roundtrip,
);
criterion_main!(benches);
