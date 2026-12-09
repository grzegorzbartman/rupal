<?php

/**
 * @file
 * Golden HTML of `status_messages` (StatusMessages::renderMessages) in the
 * default theme, for the messages that the Rupal parity check adds with
 * `/_rupal/debug/message` (docs/guides/menu.md). Read-only: the messages are
 * deleted by rendering them; no session is saved.
 *
 * Usage: drush php:script messages.php -- <out.html>
 */

use Drupal\Core\Render\Element\StatusMessages;
use Drupal\Core\Render\Markup;

$out = $extra[0] ?? '/tmp/messages.html';
$messenger = \Drupal::messenger();
$messenger->deleteAll();
$messenger->addStatus('Saved <b>plain</b> & done');
$messenger->addStatus(Markup::create('Second <em>markup</em> message'));
$messenger->addError('Something went wrong');
$messenger->addWarning(Markup::create('Careful <a href="/admin">here</a>'));
$build = StatusMessages::renderMessages(NULL);
$html = (string) \Drupal::service('renderer')->renderInIsolation($build);
file_put_contents($out, $html);
echo "wrote $out\n";
