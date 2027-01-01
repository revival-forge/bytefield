//! The reader and the decoders without the game: a file made here, with its packets' bytes at random.

use bytefield_bink::{Audio, Bink, Track, Video};
use std::io::Cursor;

/// A `.bik` of 64 by 48 at 25 frames a second with a sound track of each kind, and these packets.
fn file(packets: &[Vec<u8>]) -> Vec<u8> {
    let n = packets.len() as u32;
    let start = 4 * (11 + 3 * 2 + n + 1);
    let size = start + packets.iter().map(|p| p.len() as u32).sum::<u32>();
    let mut words = vec![u32::from_le_bytes(*b"BIKi"), size - 8, n, 0, 0, 64, 48, 25, 1, 0, 2];
    // each track's largest size; its rate, two channels or one, cosine or Fourier; its number
    words.extend([0, 0, 44100 | 0x3000_0000, 22050, 0, 1]);
    let mut at = start;
    for p in packets {
        words.push(at | 1);
        at += p.len() as u32;
    }
    words.push(at);
    let mut b: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    b.extend(packets.iter().flatten());
    b
}

/// A frame's packet: the two sounds, each after its length, then the picture.
fn packet(sounds: [&[u8]; 2], picture: &[u8]) -> Vec<u8> {
    let mut b = Vec::new();
    for s in sounds {
        b.extend((s.len() as u32).to_le_bytes());
        b.extend(s);
    }
    b.extend(picture);
    b
}

#[test]
fn a_file_is_read_as_it_was_made() {
    let mut f = Bink::open(Cursor::new(file(&[packet([b"abcd", b""], b"picture."), packet([b"", b"xyz"], b"next")]))).unwrap();
    assert_eq!((f.header.version, f.header.width, f.header.height, f.header.fps(), f.frames()), (b'i', 64, 48, 25.0, 2));
    assert_eq!(f.header.tracks, [Track { rate: 44100, channels: 2, dct: true }, Track { rate: 22050, channels: 1, dct: false }]);
    let p = f.packet(0).unwrap();
    assert_eq!((p.sound(0), p.sound(1), p.sound(2), p.picture()), (&b"abcd"[..], &b""[..], &b""[..], &b"picture."[..]));
    let p = f.packet(1).unwrap();
    assert_eq!((p.sound(0), p.sound(1), p.picture()), (&b""[..], &b"xyz"[..], &b"next"[..]));
    assert!(f.packet(2).is_err());
}

#[test]
fn what_is_not_a_movie_is_refused() {
    let good = file(&[packet([b"", b""], b"picture.")]);
    assert!(Bink::open(Cursor::new(&good[..])).is_ok());
    assert!(Bink::open(Cursor::new(&b""[..])).is_err());
    assert!(Bink::open(Cursor::new(&good[..40])).is_err());
    // word by word: another signature, too many frames, no width, no height, no rate, too many tracks
    for (word, v) in [(0, 0), (2, u32::MAX), (5, 0), (6, 0), (7, 0), (8, 0), (10, 1000)] {
        let mut b = good.clone();
        b[word * 4..][..4].copy_from_slice(&v.to_le_bytes());
        assert!(Bink::open(Cursor::new(b)).is_err(), "word {word}");
    }
    // a sound longer than its packet
    let mut long = packet([b"", b""], b"picture.");
    long[0] = 200;
    assert!(Bink::open(Cursor::new(file(&[long]))).unwrap().packet(0).is_err());
}

/// Packets of random bytes: errors at most, and a picture of the right size whatever came.
#[test]
fn random_packets_do_not_crash() {
    let mut x = 12345u32;
    let mut random = move || {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (x >> 8) as u8
    };
    let mut decoded = 0;
    for _ in 0..300 {
        let mut bytes = |n: usize| (0..n).map(|_| random()).collect::<Vec<u8>>();
        let packets: Vec<Vec<u8>> = (0..4).map(|_| packet([&bytes(600), &bytes(600)], &bytes(2000))).collect();
        let mut f = Bink::open(Cursor::new(file(&packets))).unwrap();
        let (mut v, mut out) = (Video::new(&f.header), Vec::new());
        let mut a: Vec<Audio> = f.header.tracks.iter().map(Audio::new).collect();
        for i in 0..f.frames() {
            let p = f.packet(i).unwrap();
            let _ = v.decode(p.picture());
            for (t, a) in a.iter_mut().enumerate() {
                let _ = a.decode(p.sound(t), &mut out);
            }
        }
        decoded += out.len();
        let mut picture = Vec::new();
        v.rgba(&mut picture);
        assert_eq!(picture.len(), 64 * 48 * 4);
    }
    assert!(decoded > 0, "some of the sound got through");
}
