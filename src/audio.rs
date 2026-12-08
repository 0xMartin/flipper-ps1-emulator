//! Queued stereo audio; SDL is used for sound only, not for the FlipCTL window.

use sdl2::audio::{AudioQueue, AudioSpecDesired};

pub struct Audio {
    queue: Option<AudioQueue<i16>>,
    rate: u32,
    subsystem: sdl2::AudioSubsystem,
    _sdl: sdl2::Sdl,
}

impl Audio {
    pub fn open(sample_rate: f64) -> Result<Self, String> {
        let sdl = sdl2::init().map_err(|error| format!("cannot initialize SDL: {error}"))?;
        let subsystem = sdl
            .audio()
            .map_err(|error| format!("cannot initialize audio: {error}"))?;
        let mut audio = Self {
            queue: None,
            rate: 0,
            subsystem,
            _sdl: sdl,
        };
        audio.configure(sample_rate)?;
        Ok(audio)
    }

    pub fn configure(&mut self, sample_rate: f64) -> Result<(), String> {
        if !sample_rate.is_finite() || !(1000.0..=384_000.0).contains(&sample_rate) {
            return Err("invalid core audio sample rate".into());
        }
        let rate = sample_rate.round() as u32;
        if self.queue.is_some() && self.rate == rate {
            return Ok(());
        }
        self.queue = None;
        let spec = AudioSpecDesired {
            freq: Some(rate as i32),
            channels: Some(2),
            samples: Some(1024),
        };
        let queue = self
            .subsystem
            .open_queue::<i16, _>(None, &spec)
            .map_err(|error| format!("cannot open audio output: {error}"))?;
        queue.resume();
        self.queue = Some(queue);
        self.rate = rate;
        Ok(())
    }

    pub fn submit(&mut self, samples: &[i16]) -> Result<(), String> {
        if samples.len() % 2 != 0 {
            return Err("audio must contain interleaved stereo samples".into());
        }
        if samples.len() > u32::MAX as usize / std::mem::size_of::<i16>() {
            return Err("audio batch too large".into());
        }
        let queue = self
            .queue
            .as_ref()
            .ok_or("audio output is not configured")?;
        if queue.size() > self.rate {
            queue.clear();
            eprintln!("Audio queue overrun; discarded buffered audio");
        }
        queue
            .queue_audio(samples)
            .map_err(|error| format!("cannot submit audio: {error}"))
    }
}
