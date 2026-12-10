import 'package:flutter/material.dart';
import 'package:provider/provider.dart';

import '../l10n/app_localizations.dart';
import '../providers/auth_provider.dart';
import '../services/api_exception.dart';
import '../services/google_sign_in_service.dart';
import '../utils/app_theme.dart';
import 'google_confirmation.dart';

/// Asks for the confirmation of `DELETE /auth/me` and sends it
/// ([AuthProvider.deleteAccount]). An account with a password confirms with
/// it; a Google account (`User.isGoogleUser`) with a fresh Google ID token
/// ([GoogleConfirmation]), or a notice when Google cannot give one; a guest
/// with the password this device keeps for it ([AuthProvider.guestPassword]),
/// which the player never saw — nothing to type. Opened
/// from the account page ([AccountScreen]): Google Play wants deletion
/// reachable in the app.
///
/// On success the session is erased and the router, which follows
/// [AuthProvider], shows the login screen; the dialog goes with the screen
/// under it. A refusal stays in the dialog, still signed in.
Future<void> showDeleteAccountDialog(BuildContext context) => showDialog<void>(
  context: context,
  builder: (_) => const DeleteAccountDialog(),
);

class DeleteAccountDialog extends StatefulWidget {
  const DeleteAccountDialog({super.key});

  @override
  State<DeleteAccountDialog> createState() => _DeleteAccountDialogState();
}

class _DeleteAccountDialogState extends State<DeleteAccountDialog> {
  final _password = TextEditingController();
  late final AuthProvider _auth;
  late final bool _isGoogle;

  /// A guest's generated password, which confirms unseen.
  late final String? _guestPassword;
  bool _busy = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _auth = context.read<AuthProvider>();
    _isGoogle = _auth.user?.isGoogleUser ?? false;
    _guestPassword = _auth.guestPassword;
  }

  @override
  void dispose() {
    _password.dispose();
    super.dispose();
  }

  Future<void> _delete({String? password, String? credential}) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await _auth.deleteAccount(password: password, credential: credential);
    } catch (error) {
      _refused(error);
      return;
    }
    // Signed out: the router replaces the screens, this dialog with them.
    // Closed here only while it is still the top route. Once the router has
    // swapped the pages the dialog stays built one more frame, its route
    // gone: `mounted` is still true, and a pop would take the login page
    // instead and leave the navigator empty — the black screen of 1.0.4,
    // when the Keystore erased the session within that frame.
    if (mounted && (ModalRoute.isCurrentOf(context) ?? false)) {
      Navigator.of(context).pop();
    }
  }

  void _refused(Object error) {
    debugPrint('Account not deleted: $error');
    if (!mounted) return;
    setState(() {
      _busy = false;
      _error = deleteAccountErrorText(AppLocalizations.of(context), error);
    });
  }

  @override
  Widget build(BuildContext context) {
    final l10n = AppLocalizations.of(context);
    final guestPassword = _guestPassword;
    final canSubmitPassword =
        !_busy && (guestPassword != null || _password.text.isNotEmpty);
    return AlertDialog(
      key: const Key('delete-account-dialog'),
      title: Text(l10n.deleteAccountTitle),
      content: SingleChildScrollView(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(l10n.deleteAccountBody),
            const SizedBox(height: 16),
            if (_isGoogle)
              GoogleConfirmation(
                hint: l10n.deleteAccountGoogleHint,
                unavailable: l10n.deleteAccountGoogleUnavailable,
                buttonKey: const Key('delete-account-google'),
                unavailableKey: const Key('delete-account-google-unavailable'),
                enabled: !_busy,
                onCredential: (token) => _delete(credential: token),
                onError: _refused,
              )
            else if (guestPassword == null)
              TextField(
                key: const Key('delete-account-password'),
                controller: _password,
                obscureText: true,
                enabled: !_busy,
                autofillHints: const [AutofillHints.password],
                decoration: InputDecoration(
                  labelText: l10n.deleteAccountPasswordLabel,
                ),
                onChanged: (_) => setState(() {}),
                onSubmitted: (value) {
                  if (canSubmitPassword) _delete(password: value);
                },
              ),
            if (_error != null) ...[
              const SizedBox(height: 12),
              Text(
                _error!,
                key: const Key('delete-account-error'),
                style: const TextStyle(color: AppColors.error),
              ),
            ],
          ],
        ),
      ),
      actions: [
        TextButton(
          key: const Key('delete-account-cancel'),
          onPressed: _busy ? null : () => Navigator.of(context).pop(),
          child: Text(l10n.cancelButton),
        ),
        if (!_isGoogle)
          TextButton(
            key: const Key('delete-account-confirm'),
            onPressed: canSubmitPassword
                ? () => _delete(password: guestPassword ?? _password.text)
                : null,
            style: TextButton.styleFrom(foregroundColor: AppColors.error),
            child: Text(l10n.deleteAccountConfirm),
          ),
      ],
    );
  }
}

/// The text of a refused deletion; the backend's message is never shown.
String deleteAccountErrorText(AppLocalizations l10n, Object error) {
  if (error is GoogleSignInFailure) return l10n.errorGoogleConfirmation;
  if (error is! ApiException) return l10n.errorGeneric;
  if (error.isConnectivity) return l10n.errorNetwork;
  return switch (error.code) {
    ApiErrorCode.invalidPassword ||
    ApiErrorCode.missingConfirmation => l10n.errorWrongPassword,
    ApiErrorCode.googleAuthFailed => l10n.errorGoogleConfirmation,
    ApiErrorCode.activeParty => l10n.deleteAccountErrorActiveParty,
    ApiErrorCode.lastAdmin => l10n.deleteAccountErrorLastAdmin,
    _ => l10n.errorGeneric,
  };
}
