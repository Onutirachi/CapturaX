//! The mouse wheel over a dock button (the volume's and the ambient light's), turned into notches.
//! Pure; shared by the features whose button takes the wheel.

/// Logical pixels of wheel move per notch, as Slint counts a mouse wheel line.
const WHEEL_NOTCH: f32 = 60.0;

/// Turns the wheel's moves over a button into notches, keeping the remainder so a touchpad's
/// small moves add up.
#[derive(Debug, Default)]
pub struct Wheel {
    rest: f32,
}

impl Wheel {
    /// Whole notches in this move plus what the last ones left; positive is up (more).
    pub fn notches(&mut self, delta: f32) -> i32 {
        // A turn the other way drops what the last direction left.
        if delta * self.rest < 0.0 {
            self.rest = 0.0;
        }
        self.rest += delta / WHEEL_NOTCH;
        let notches = self.rest.trunc();
        self.rest -= notches;
        notches as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_counts_notches_and_keeps_the_rest() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel.notches(60.0), 1);
        assert_eq!(wheel.notches(-120.0), -2);
        // A touchpad: small moves add up to a notch.
        assert_eq!(wheel.notches(25.0), 0);
        assert_eq!(wheel.notches(25.0), 0);
        assert_eq!(wheel.notches(25.0), 1);
        // Turning back drops the rest of the other way.
        assert_eq!(wheel.notches(-50.0), 0);
        assert_eq!(wheel.notches(-20.0), -1);
    }
}
