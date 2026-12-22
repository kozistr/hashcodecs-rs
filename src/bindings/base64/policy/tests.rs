use super::*;
use crate::base64::Base64Error;

fn prepared_policy() -> PreparedPolicy {
    PreparedPolicy {
        altchars: None,
        warning_altchars: None,
        warning_scan: WarningScan::Pending,
        urlsafe_warning: false,
        alphabet: None,
        validation: Validation::Lenient,
        padding: Padding::Padded,
        ignored: None,
        canonical: false,
    }
}

#[test]
fn select_decode_routes() {
    for (policy, empty_ignorechars, urlsafe_exclusive_alphabet, expected) in [
        (
            PreparedPolicy {
                validation: Validation::Strict,
                ..prepared_policy()
            },
            false,
            false,
            DecodeRoute::Strict { urlsafe_315: false },
        ),
        (
            PreparedPolicy {
                altchars: Some(*b"-_"),
                warning_altchars: Some(*b"-_"),
                validation: Validation::Strict,
                padding: Padding::Unpadded,
                ..prepared_policy()
            },
            false,
            true,
            DecodeRoute::Strict { urlsafe_315: true },
        ),
        (
            prepared_policy(),
            false,
            false,
            DecodeRoute::LenientDirect { urlsafe_315: false },
        ),
        (
            PreparedPolicy {
                altchars: Some(*b"@#"),
                warning_altchars: Some(*b"@#"),
                padding: Padding::Unpadded,
                ..prepared_policy()
            },
            false,
            false,
            DecodeRoute::LenientCustom,
        ),
        (
            PreparedPolicy {
                canonical: true,
                ..prepared_policy()
            },
            false,
            false,
            DecodeRoute::Configured(ConfiguredShortcut::StandardStrict),
        ),
        (
            PreparedPolicy {
                padding: Padding::Unpadded,
                canonical: true,
                ..prepared_policy()
            },
            false,
            false,
            DecodeRoute::Configured(ConfiguredShortcut::CanonicalUnpadded),
        ),
        (
            PreparedPolicy {
                altchars: Some(*b"@#"),
                warning_altchars: Some(*b"@#"),
                validation: Validation::Strict,
                ignored: Some(IgnoredBytes::default()),
                ..prepared_policy()
            },
            false,
            false,
            DecodeRoute::Configured(ConfiguredShortcut::None),
        ),
        (
            PreparedPolicy {
                ignored: Some(IgnoredBytes::default()),
                ..prepared_policy()
            },
            false,
            false,
            DecodeRoute::Configured(ConfiguredShortcut::None),
        ),
        (
            PreparedPolicy {
                ignored: Some(IgnoredBytes::default()),
                ..prepared_policy()
            },
            true,
            false,
            DecodeRoute::Configured(ConfiguredShortcut::StandardStrict),
        ),
    ] {
        assert_eq!(
            select_route(&policy, empty_ignorechars, urlsafe_exclusive_alphabet),
            expected,
            "altchars={:?} validation={:?} padding={:?} ignorechars={} empty_ignorechars={empty_ignorechars} canonical={} urlsafe_exclusive_alphabet={urlsafe_exclusive_alphabet}",
            policy.altchars,
            policy.validation,
            policy.padding,
            policy.ignored.is_some(),
            policy.canonical,
        );
    }
}

#[test]
fn handle_probe_errors() {
    let small = Base64Error::OutputTooSmall {
        required: 3,
        provided: 2,
    };
    assert_eq!(
        DecodeAttempt::Probe.error_writes(),
        ErrorWrites::ValidatedPrefix
    );
    assert_eq!(DecodeAttempt::Strict.error_writes(), ErrorWrites::MayWrite);
    assert_eq!(DecodeAttempt::Probe.accept::<usize>(Err(small)), Ok(None));
    assert_eq!(
        DecodeAttempt::Strict.accept::<usize>(Err(small)),
        Err(small)
    );

    for attempt in [DecodeAttempt::Probe, DecodeAttempt::Strict] {
        assert_eq!(
            attempt.accept::<usize>(Err(Base64Error::InvalidInput)),
            Ok(None)
        );
        assert_eq!(attempt.accept(Ok(3)), Ok(Some(3)));
    }
}
