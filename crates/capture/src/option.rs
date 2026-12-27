//! Element properties set from text, where the installed GStreamer may lack a property or a value
//! (reliability FR-012): gstreamer-rs's `set_property_from_str` panics on either.

use gst::glib;
use gst::prelude::*;

/// Sets `name` from text; a property or value the element does not take is logged and skipped.
pub fn set_option(element: &impl IsA<gst::Element>, name: &str, value: &str) {
    let element = element.as_ref();
    if let Err(reason) = try_set(element, name, value) {
        let kind = element.factory().map(|f| f.name().to_string()).unwrap_or_default();
        log::warn!("option skipped: {kind} {name}={value}: {reason}");
    }
}

fn try_set(element: &gst::Element, name: &str, value: &str) -> Result<(), &'static str> {
    let property = element.find_property(name).ok_or("unknown property")?;
    let flags = property.flags();
    if !flags.contains(glib::ParamFlags::WRITABLE) || flags.contains(glib::ParamFlags::CONSTRUCT_ONLY) {
        return Err("not writable");
    }
    let value = glib::Value::deserialize(value, property.value_type()).map_err(|_| "unknown value")?;
    // GLib clamps a value out of range only for a property that allows it.
    if !flags.contains(glib::ParamFlags::LAX_VALIDATION) && !in_range(&property, &value) {
        return Err("value out of range");
    }
    element.set_property_from_value(name, &value);
    Ok(())
}

/// Whether a number is within the property's limits; true for any other type.
fn in_range(property: &glib::ParamSpec, value: &glib::Value) -> bool {
    macro_rules! check {
        ($($spec:ty: $number:ty),*) => {
            $(if let (Some(spec), Ok(number)) = (property.downcast_ref::<$spec>(), value.get::<$number>()) {
                return (spec.minimum()..=spec.maximum()).contains(&number);
            })*
        };
    }
    check!(
        glib::ParamSpecInt: i32,
        glib::ParamSpecUInt: u32,
        glib::ParamSpecInt64: i64,
        glib::ParamSpecUInt64: u64,
        glib::ParamSpecFloat: f32,
        glib::ParamSpecDouble: f64
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_property_or_value_is_skipped() {
        gst::init().unwrap();
        let queue = gst::ElementFactory::make("queue").build().unwrap();
        set_option(&queue, "leaky", "downstream");
        set_option(&queue, "max-size-buffers", "7");
        // Each of these panics in `set_property_from_str`.
        for (name, value, reason) in [
            ("no-such-property", "1", "unknown property"),
            ("leaky", "sideways", "unknown value"),
            ("max-size-buffers", "many", "unknown value"),
            ("current-level-buffers", "1", "not writable"),
        ] {
            assert_eq!(try_set(&queue, name, value), Err(reason), "{name}={value}");
            set_option(&queue, name, value);
        }
        let leaky = queue.property_value("leaky");
        assert_eq!(leaky.serialize().unwrap(), "downstream");
        assert_eq!(queue.property::<u32>("max-size-buffers"), 7);

        let source = gst::ElementFactory::make("audiotestsrc").build().unwrap();
        assert_eq!(try_set(&source, "volume", "2.0"), Err("value out of range"));
        assert_eq!(try_set(&source, "samplesperbuffer", "0"), Err("value out of range"));
    }
}
