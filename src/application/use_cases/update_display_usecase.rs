use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use thiserror::Error;

use crate::{
    application::use_cases::read_temperatures_usecase::TemperaturesDto,
    domain::{
        entities::temperature::Temperature,
        ports::display_port::{DisplayPort, DisplayPortError},
    },
};

#[derive(Error, Debug)]
pub enum UpdateDisplayError {
    #[error(transparent)]
    Display(#[from] DisplayPortError),
}

/// Temperatures (°C) above which the corresponding value blinks on the display.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AlertThresholds {
    pub cpu: Option<u16>,
    pub gpu: Option<u16>,
}

pub struct UpdateDisplayUseCase {
    display_port: Arc<dyn DisplayPort>,
    thresholds: AlertThresholds,
    hidden_phase: AtomicBool,
}

impl UpdateDisplayUseCase {
    pub fn new(display_port: Arc<dyn DisplayPort>, thresholds: AlertThresholds) -> Self {
        Self {
            display_port,
            thresholds,
            hidden_phase: AtomicBool::new(false),
        }
    }

    /// Flips the blink phase; call at the desired blink rate.
    pub fn toggle_blink(&self) {
        self.hidden_phase.fetch_xor(true, Ordering::Relaxed);
    }

    /// Sends cached readings to keep the display visible between sensor polls.
    /// Values above their threshold are blanked during the hidden blink phase.
    pub async fn execute(&self, readings: &TemperaturesDto) -> Result<(), UpdateDisplayError> {
        let hidden = self.hidden_phase.load(Ordering::Relaxed);
        let blank = Temperature::new(0);
        let cpu = visible(readings.cpu.as_ref(), self.thresholds.cpu, hidden, &blank);
        let gpu = visible(readings.gpu.as_ref(), self.thresholds.gpu, hidden, &blank);
        self.display_port.display_temperatures(cpu, gpu).await?;

        Ok(())
    }
}

/// Returns the value to show; a zero temperature blanks the digits on the display.
fn visible<'a>(
    temperature: Option<&'a Temperature>,
    threshold: Option<u16>,
    hidden: bool,
    blank: &'a Temperature,
) -> Option<&'a Temperature> {
    match (temperature, threshold) {
        (Some(t), Some(limit)) if hidden && t.temperature() > limit => Some(blank),
        _ => temperature,
    }
}

#[cfg(test)]
mod tests {
    use super::visible;
    use crate::domain::entities::temperature::Temperature;

    #[test]
    fn blanks_only_above_threshold_in_hidden_phase() {
        let blank = Temperature::new(0);
        let hot = Temperature::new(90);
        let cool = Temperature::new(60);
        assert_eq!(
            visible(Some(&hot), Some(80), true, &blank)
                .unwrap()
                .temperature(),
            0
        );
        assert_eq!(
            visible(Some(&hot), Some(80), false, &blank)
                .unwrap()
                .temperature(),
            90
        );
        assert_eq!(
            visible(Some(&cool), Some(80), true, &blank)
                .unwrap()
                .temperature(),
            60
        );
        assert_eq!(
            visible(Some(&hot), None, true, &blank)
                .unwrap()
                .temperature(),
            90
        );
        assert!(visible(None, Some(80), true, &blank).is_none());
    }
}
