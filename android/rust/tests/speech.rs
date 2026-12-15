use dictor_android::{
    asr::{engine::AsrEngine, formatting::compose_with_prefix},
    audio::resample::Resampler16k,
    memory::Lang,
    speech::{Command, Outcome, Speech, Transcript},
};
use std::time::Duration;
use tinyasr::{Event, Options, Session, Word};

// «Hello world»: параметры синтеза для решётчатого фильтра на 16 кГц.
// Кадр 30 мс: период (0 — шум), амплитуда, 12 коэффициентов отражения × 1000.
fn hello_world_48k() -> Vec<i16> {
    #[rustfmt::skip]
    let frames = [
        [102, 183, -873, 862, -698, 291, 145, 180, 58, 231, 253, 191, 70, -73],
        [0, 1642, -942, 767, -763, 271, -23, 22, -138, 138, 8, 176, -56, -144],
        [175, 4998, -963, 799, -472, 377, -247, 71, 90, 112, -264, 451, -174, -1],
        [177, 6728, -949, 847, -350, 558, -465, 161, -147, -30, -55, 437, -107, 399],
        [175, 3849, -964, 781, -318, 760, -534, 98, -289, -82, -34, 312, -57, 538],
        [163, 1503, -988, 842, -242, 700, -638, 87, -319, -213, 410, 253, 160, 440],
        [142, 3492, -980, 675, -398, 774, -353, 217, -321, -184, -136, 296, -16, 325],
        [143, 6208, -954, 754, -373, 762, -428, 162, -337, -160, -62, 531, -136, 381],
        [152, 5571, -961, 812, -317, 555, -150, -106, -229, 301, -542, 623, -110, 154],
        [162, 3421, -971, 896, -368, 530, -245, -216, -220, 313, -400, 556, 80, -73],
        [173, 1794, -983, 948, -232, 252, -146, -182, -541, 520, -189, 62, 408, 161],
        [180, 697, -992, 983, -229, -105, -211, -199, -519, 347, 200, -147, 261, 258],
        [184, 306, -993, 988, -442, -455, -260, -6, -91, 209, 96, -92, 132, 221],
        [183, 646, -989, 985, -493, -48, -272, -256, 91, 363, -271, -299, 303, 360],
        [183, 1260, -985, 964, -401, 288, -612, -107, 451, 289, -504, -126, 355, 153],
        [186, 1729, -980, 938, -397, 395, -770, 176, 617, 61, -413, -57, 153, 146],
        [195, 2184, -974, 948, -676, 210, -615, 357, 620, 73, -344, -4, 111, 114],
        [161, 1982, -956, 949, -887, 201, -335, 496, 547, -141, -307, 61, 120, 142],
        [165, 2541, -960, 933, -830, 336, -301, 348, 303, -119, -239, 258, 59, 41],
        [0, 4079, -963, 902, -515, 536, -582, 259, 84, -133, -148, 315, -110, 219],
        [187, 3811, -967, 828, -307, 721, -490, 432, -404, -232, 97, 97, 5, 342],
        [189, 3214, -965, 687, -258, 789, -433, 537, -575, -194, 11, -2, 224, 285],
        [0, 1357, -979, 726, -192, 795, -531, 474, -496, -307, 142, 11, 178, 396],
        [196, 716, -988, 875, -235, 497, -418, -67, -133, -124, -130, 363, 270, 145],
        [176, 1139, -931, -58, -238, 265, -16, -32, -62, -85, 54, -17, 26, 279],
    ];
    let mut pcm = vec![0; 1280 * 3];
    let mut state = [0.0; 13];
    let mut phase = 0;
    let mut seed = 1_u32;
    let mut prev = frames[0];
    for frame in frames {
        for i in 0..480 {
            let blend = |j: usize| prev[j] as f64 + (frame[j] - prev[j]) as f64 * i as f64 / 480.0;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let mut x = if frame[0] == 0 {
                (seed as f64 / 4294967296.0 - 0.5) * 0.3 * blend(1)
            } else if phase == 0 {
                blend(1)
            } else {
                0.0
            };
            phase = (phase + 1) % frame[0].max(1);
            for j in (0..12).rev() {
                let k = blend(j + 2) / 1000.0;
                x -= k * state[j];
                state[j + 1] = state[j] + k * x;
            }
            state[0] = x;
            pcm.extend([i16::from((x / 128.0) as i8) * 128; 3]);
        }
        prev = frame;
    }
    pcm.resize(43_200, 0);
    pcm
}

#[test]
fn worker_matches_streaming_reference_when_switching_languages() {
    let timeout = Duration::from_secs(60);
    let engine = AsrEngine::load_embedded().unwrap();
    let worker = Speech::spawn().unwrap();
    worker.send(Command::Prepare(1));
    assert!(matches!(
        worker.outcomes.recv_timeout(timeout).unwrap(),
        Outcome::Prepared(1, Ok(()))
    ));
    let signal = hello_world_48k();
    for (id, lang, code) in [(1, Lang::Ru, "ru"), (2, Lang::En, "en")] {
        let mut session = Session::new(
            engine.models(),
            &[code],
            Options {
                start_lang: code.into(),
                low_cpu: engine.cpu_profile().low_cpu,
                ..Options::default()
            },
        );
        let mut resampler = Resampler16k::new(48_000);
        let mut samples = 0;
        let mut events = Vec::new();
        worker.send(Command::Start(id, 48_000, lang, None));
        for chunk in signal.chunks(1771) {
            let pcm: Vec<_> = chunk.iter().map(|&v| f32::from(v) / 32768.0).collect();
            let block = resampler.push(&pcm, 1).0;
            samples += block.len();
            events.extend(session.push(&block));
            assert_eq!(
                worker.input.pcm(id, chunk.len(), |buf| {
                    buf.copy_from_slice(chunk);
                    true
                }),
                0
            );
        }
        worker.send(Command::Close(id));
        let tail = resampler.finish();
        assert!(!tail.is_empty());
        assert_eq!(samples + tail.len(), 14_400);
        events.extend(session.push(&tail));
        let final_events = session.finish();
        if lang == Lang::En {
            assert!(
                final_events
                    .iter()
                    .any(|event| matches!(event, Event::Commit(words) if !words.is_empty()))
            );
        }
        events.extend(final_events);
        assert_eq!(session.lang(), code);
        let mut words = Vec::new();
        for event in events {
            if let Event::Commit(part) = event {
                words.extend(part);
            }
        }
        let expected = compose_with_prefix("", false, &words, &[]);
        if lang == Lang::En {
            assert_eq!(
                expected
                    .trim_end_matches(|c: char| c.is_ascii_punctuation())
                    .to_lowercase(),
                "hello world"
            );
        }
        let Outcome::Done(done_id, text, ms) = worker.outcomes.recv_timeout(timeout).unwrap()
        else {
            panic!("Поток не завершил распознавание {code}");
        };
        assert_eq!((done_id, ms), (id, 900));
        assert_eq!(text.text(), expected);
        assert!(!text.preliminary());
    }
}

#[test]
fn partial_open_and_tail_preserve_long_text_and_join_flags() {
    let word = |text: &str, join| Word {
        text: text.into(),
        start: 0.0,
        end: 0.1,
        join,
    };
    let prefix = "Длинная фраза. ".repeat(30);
    let mut text = Transcript::default();
    text.committed = prefix.clone();
    let partial = Event::Partial {
        open: vec![word("Кто", false), word("-то", true)],
        tail: vec![word("пришёл", false), word(".", true)],
    };
    let Event::Partial { open, tail } = partial else {
        unreachable!()
    };
    text.open = open;
    text.tail = tail;
    let expected = format!("{prefix}Кто-то пришёл.");
    assert!(text.preliminary());
    assert!(text.text().chars().count() > 360);
    assert_eq!(text.text(), expected);
    assert_eq!(
        compose_with_prefix(prefix.trim_end(), true, &text.open, &text.tail),
        expected
    );
}
