<?php

/**
 * @file
 * Golden fixtures for rupal-form (Drupal 12.0.0-rc1 Form API).
 *
 * Run with `generate.sh` (drush php:script on the DDEV reference site):
 *   ddev drush php:script rupal-spikes/form/generate.php -- <out_dir>
 *
 * Outputs:
 * - element_info.json: ElementInfoManager::getInfo() of the form element
 *   types: 'core' (the plugin's getInfo() + #type + #defaults_loaded) and
 *   'site' (with hook_element_info_alter() of the site and default_admin).
 * - forms.json: forms built by FormBuilder (getForm / buildForm with POST
 *   input / programmatic submitForm): the processed render array, form state
 *   (errors, values, storage, flags), messenger messages and the HTML of
 *   renderRoot() under default_admin. Sample forms carry their raw build.
 *
 * The script changes nothing on the site: every form that can write (flood,
 * watchdog, form cache) runs inside a database transaction that is rolled
 * back; messages are deleted from the messenger.
 *
 * Encoding: MarkupInterface objects (TranslatableMarkup, Markup,
 * FormattableMarkup) are {"__markup": "..."}; [class, method] callables are
 * "class::method"; other objects are {"__object": class}; empty arrays are
 * [] (JSON list).
 */

use Drupal\Component\Utility\Html;
use Drupal\Core\Form\FormBase;
use Drupal\Core\Form\FormState;
use Drupal\Core\Form\FormStateInterface;
use Drupal\Core\Form\EnforcedResponseException;
use Symfony\Component\HttpFoundation\Request;

$out_dir = rtrim($extra[0] ?? '', '/');
if ($out_dir === '') {
  fwrite(STDERR, "usage: generate.php -- <out_dir>\n");
  exit(1);
}

function rf_enc($v) {
  if ($v instanceof \Drupal\Component\Render\MarkupInterface) {
    return ['__markup' => (string) $v];
  }
  if ($v instanceof \Drupal\Core\Url) {
    return ['__url' => $v->isRouted() ? ['route' => $v->getRouteName(), 'params' => $v->getRouteParameters()] : ['uri' => $v->getUri()]];
  }
  if (is_object($v)) {
    return ['__object' => get_class($v)];
  }
  if (is_array($v)) {
    if (count($v) === 2 && array_is_list($v) && is_string($v[0] ?? NULL) && is_string($v[1] ?? NULL) && class_exists($v[0]) && method_exists($v[0], $v[1])) {
      return $v[0] . '::' . $v[1];
    }
    if (count($v) === 2 && array_is_list($v) && is_object($v[0] ?? NULL) && is_string($v[1] ?? NULL)) {
      return get_class($v[0]) . '::' . $v[1];
    }
    $out = [];
    foreach ($v as $k => $x) {
      $out[$k] = rf_enc($x);
    }
    return $out;
  }
  return $v;
}

function rf_json($data) {
  return json_encode($data, JSON_PRESERVE_ZERO_FRACTION | JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR) . "\n";
}

// ---------------------------------------------------------------------------
// Element info.
// ---------------------------------------------------------------------------
$types = ['form', 'textfield', 'textarea', 'password', 'password_confirm', 'email', 'number', 'select', 'checkbox', 'checkboxes', 'radio', 'radios', 'hidden', 'value', 'token', 'submit', 'button', 'actions', 'fieldset', 'details', 'container', 'item', 'machine_name', 'weight', 'date'];
$eim = \Drupal::service('plugin.manager.element_info');
$info = [];
foreach ($types as $type) {
  $core = $eim->createInstance($type)->getInfo();
  $core['#type'] = $type;
  $core += ['#defaults_loaded' => TRUE];
  $info[$type] = ['core' => rf_enc($core), 'site' => rf_enc($eim->getInfo($type))];
}
file_put_contents("$out_dir/element_info.json", rf_json($info));

// ---------------------------------------------------------------------------
// Sample form class: the build comes from the case.
// ---------------------------------------------------------------------------
class RupalFormSample extends FormBase {
  public static string $id = 'rupal_form_sample';
  public static array $build = [];
  public static array $log = [];

  public function getFormId() {
    return static::$id;
  }

  public function buildForm(array $form, FormStateInterface $form_state) {
    foreach (static::$build as $k => $v) {
      $form[$k] = $v;
    }
    return $form;
  }

  public function validateForm(array &$form, FormStateInterface $form_state) {
    static::$log[] = 'validateForm';
    if ($form_state->getValue('title') === 'invalid') {
      $form_state->setErrorByName('title', 'Title may not be "invalid".');
    }
  }

  public function submitForm(array &$form, FormStateInterface $form_state) {
    static::$log[] = 'submitForm';
    $form_state->set('submitted_title', $form_state->getValue('title'));
    $form_state->setRedirect('user.login');
  }

  public static function exists($value) {
    return $value === 'taken';
  }

  public static function previewSubmit(array &$form, FormStateInterface $form_state) {
    static::$log[] = 'previewSubmit';
    $form_state->setRebuild();
  }

  public static function elementValidate(array &$element, FormStateInterface $form_state, array &$complete_form) {
    static::$log[] = 'elementValidate:' . implode('][', $element['#parents']);
    if ($element['#value'] === 'bad') {
      $form_state->setError($element, 'Element value is bad.');
    }
  }

}

/**
 * A UserLoginForm whose submit only records (no login finalizer).
 */
class RupalFormLoginRecorder extends \Drupal\user\Form\UserLoginForm {

  public function submitForm(array &$form, FormStateInterface $form_state) {
    $form_state->set('rupal_submit_called', TRUE);
  }

}

$sample_elements = [
  'title' => ['#type' => 'textfield', '#title' => 'Title', '#required' => TRUE, '#maxlength' => 20, '#default_value' => 'Hello', '#description' => 'The title.'],
  'body' => ['#type' => 'textarea', '#title' => 'Body', '#rows' => 3, '#default_value' => "Line 1\nLine 2"],
  'secret' => ['#type' => 'password', '#title' => 'Secret', '#size' => 25],
  'mail' => ['#type' => 'email', '#title' => 'Email'],
  'count' => ['#type' => 'number', '#title' => 'Count', '#min' => 1, '#max' => 10, '#step' => 1, '#default_value' => 3],
  'color' => ['#type' => 'select', '#title' => 'Color', '#options' => ['r' => 'Red', 'g' => 'Green', 'Other' => ['b' => 'Blue']], '#empty_option' => '- Select -', '#required' => TRUE],
  'agree' => ['#type' => 'checkbox', '#title' => 'I agree', '#default_value' => 1],
  'tags' => ['#type' => 'checkboxes', '#title' => 'Tags', '#options' => ['a' => 'Alpha', 'b' => 'Beta', 3 => 'Three'], '#default_value' => ['a']],
  'size' => ['#type' => 'radios', '#title' => 'Size', '#options' => ['s' => 'Small', 'l' => 'Large'], '#default_value' => 's'],
  'hidden_thing' => ['#type' => 'hidden', '#value' => 'hv'],
  'internal' => ['#type' => 'value', '#value' => ['x' => 1]],
  'info' => ['#type' => 'item', '#title' => 'Info', '#markup' => 'Some <em>info</em>'],
  'group' => [
    '#type' => 'fieldset',
    '#title' => 'Group',
    '#tree' => TRUE,
    'inner' => ['#type' => 'textfield', '#title' => 'Inner', '#element_validate' => ['RupalFormSample::elementValidate']],
    'deep' => ['#type' => 'container', 'leaf' => ['#type' => 'textfield', '#title' => 'Leaf', '#size' => 10]],
  ],
  'more' => [
    '#type' => 'details',
    '#title' => 'More',
    '#open' => TRUE,
    'weight' => ['#type' => 'weight', '#title' => 'Weight', '#delta' => 3, '#default_value' => 1],
    'machine' => ['#type' => 'machine_name', '#title' => 'Machine name', '#default_value' => '', '#required' => FALSE, '#machine_name' => ['exists' => 'RupalFormSample::exists']],
  ],
  'when' => ['#type' => 'date', '#title' => 'When', '#default_value' => '2026-01-02'],
  'actions' => [
    '#type' => 'actions',
    'submit' => ['#type' => 'submit', '#value' => 'Save', '#button_type' => 'primary'],
    'preview' => ['#type' => 'submit', '#value' => 'Preview', '#submit' => ['RupalFormSample::previewSubmit'], '#limit_validation_errors' => [['title']]],
    'reset' => ['#type' => 'button', '#value' => 'Reset'],
  ],
];

$samples = [
  ['name' => 'sample_get', 'id' => 'rupal_form_sample', 'build' => $sample_elements, 'input' => NULL],
  ['name' => 'sample_post_valid', 'id' => 'rupal_form_sample', 'build' => $sample_elements, 'input' => [
    'title' => 'My title', 'body' => 'Text', 'secret' => 's3', 'mail' => 'a@example.com', 'count' => '4', 'color' => 'b', 'agree' => '1',
    'tags' => ['a' => 'a', 'b' => 'b'], 'size' => 'l', 'group' => ['inner' => 'ok', 'deep' => ['leaf' => 'L']], 'weight' => '2', 'machine' => 'my_name', 'when' => '2026-05-06',
    'op' => 'Save',
  ]],
  ['name' => 'sample_post_invalid', 'id' => 'rupal_form_sample', 'build' => $sample_elements, 'input' => [
    'title' => '', 'body' => 'Text', 'mail' => 'not-an-email', 'count' => '42', 'color' => 'zz', 'tags' => ['q' => 'q'], 'size' => 'm',
    'group' => ['inner' => 'bad'], 'weight' => '9', 'machine' => 'taken', 'when' => 'nope', 'op' => 'Save',
  ]],
  ['name' => 'sample_post_too_long', 'id' => 'rupal_form_sample', 'build' => $sample_elements, 'input' => [
    'title' => str_repeat('x', 25), 'color' => '', 'count' => 'abc', 'machine' => 'Bad Name!', 'op' => 'Save',
  ]],
  ['name' => 'sample_post_form_validate', 'id' => 'rupal_form_sample', 'build' => $sample_elements, 'input' => [
    'title' => 'invalid', 'color' => 'r', 'op' => 'Save',
  ]],
  ['name' => 'sample_post_preview', 'id' => 'rupal_form_sample', 'build' => $sample_elements, 'input' => [
    'title' => 'Preview me', 'color' => '', 'op' => 'Preview',
  ]],
  ['name' => 'sample_post_no_button', 'id' => 'rupal_form_sample', 'build' => $sample_elements, 'input' => [
    'title' => 'No button', 'color' => 'g',
  ]],
  ['name' => 'sample_get_method', 'id' => 'rupal_form_sample_get', 'build' => ['#method' => 'get', 'q' => ['#type' => 'textfield', '#title' => 'Search'], 'go' => ['#type' => 'submit', '#value' => 'Go']], 'input' => NULL],
];

// The reference site has no key_value_expire table: creating it is DDL,
// which commits the open transaction in MySQL. The form cache writes to a
// memory store instead (the form_cache service is created after this).
class RupalFormMemoryExpirable extends \Drupal\Core\KeyValueStore\MemoryStorage implements \Drupal\Core\KeyValueStore\KeyValueStoreExpirableInterface {
  public array $expires = [];
  public function setWithExpire($key, $value, $expire) {
    $this->expires[$key] = $expire;
    $this->set($key, $value);
  }
  public function setWithExpireIfNotExists($key, $value, $expire) {
    $this->expires[$key] = $expire;
    return $this->setIfNotExists($key, $value);
  }
  public function setMultipleWithExpire(array $data, $expire) {
    foreach ($data as $k => $v) {
      $this->setWithExpire($k, $v, $expire);
    }
  }
}
class RupalFormMemoryExpirableFactory implements \Drupal\Core\KeyValueStore\KeyValueExpirableFactoryInterface {
  public array $stores = [];
  public function get($collection) {
    return $this->stores[$collection] ??= new RupalFormMemoryExpirable($collection);
  }
}
$kv_expirable = new RupalFormMemoryExpirableFactory();
\Drupal::getContainer()->set('keyvalue.expirable', $kv_expirable);
$form_cache_kv = (fn() => $this->keyValueExpirableFactory)->call((fn() => $this->formCache)->call(\Drupal::formBuilder()));
if ($form_cache_kv !== $kv_expirable) {
  throw new \RuntimeException('form_cache already uses the database key_value_expire factory');
}

// The site's main request is drush's; a request for /rupal-form-test is
// pushed for each case so that buildFormAction() is stable.
$main = \Drupal::requestStack()->getMainRequest();
$session = $main->getSession();
$renderer = \Drupal::service('renderer');
$form_builder = \Drupal::formBuilder();
$messenger = \Drupal::messenger();
$db = \Drupal::database();

function rf_state(FormStateInterface $fs) {
  $redirect = (fn() => $this->redirect)->call($fs);
  return [
    'errors' => rf_enc($fs->getErrors()),
    'values' => rf_enc($fs->getValues()),
    'storage' => rf_enc($fs->getStorage()),
    'triggering_element' => $fs->getTriggeringElement()['#name'] ?? NULL,
    'submitted' => $fs->isSubmitted(),
    'executed' => $fs->isExecuted(),
    'rebuild' => $fs->isRebuilding(),
    'programmed' => $fs->isProgrammed(),
    'process_input' => $fs->isProcessingInput(),
    'cached' => $fs->isCached(),
    'redirect' => rf_enc($redirect),
    'response' => $fs->getResponse() ? ['status' => $fs->getResponse()->getStatusCode(), 'content' => (string) $fs->getResponse()->getContent()] : NULL,
    'temporary' => rf_enc($fs->getTemporary()),
  ];
}

/**
 * FormState::$anyErrors is static: one request's errors stop the next form's
 * submit in the same PHP process. Each case is a new request.
 */
function rf_reset_any_errors() {
  \Closure::bind(static function () {
    static::$anyErrors = FALSE;
  }, NULL, FormState::class)();
}

function rf_messages() {
  $messenger = \Drupal::messenger();
  $all = rf_enc($messenger->all());
  $messenger->deleteAll();
  return $all;
}

$results = [];

foreach ($samples as $case) {
  RupalFormSample::$id = $case['id'];
  RupalFormSample::$build = $case['build'];
  RupalFormSample::$log = [];
  Html::resetSeenIds();
  rf_reset_any_errors();
  $txn = $db->startTransaction();
  try {
  $method = $case['input'] === NULL ? 'GET' : 'POST';
  $input = $case['input'] ?? [];
  if ($method === 'POST') {
    $input += ['form_id' => $case['id'], 'form_build_id' => 'form-posted-build-id'];
  }
  $request = Request::create('/rupal-form-test', $method, $method === 'POST' ? $input : []);
  $request->setSession($session);
  \Drupal::requestStack()->push($request);
  $fs = new FormState();
  $entry = ['name' => $case['name'], 'form_id' => $case['id'], 'build' => rf_enc($case['build']), 'method' => $method, 'input' => $case['input']];
  try {
    $form = $form_builder->buildForm(RupalFormSample::class, $fs);
    $entry['form'] = rf_enc($form);
    $html_form = $form;
    $entry['html'] = (string) $renderer->renderRoot($html_form);
    $entry['attached'] = rf_enc($html_form['#attached'] ?? NULL);
    $entry['cache'] = rf_enc($html_form['#cache'] ?? NULL);
  }
  catch (EnforcedResponseException $e) {
    $entry['enforced_response'] = ['status' => $e->getResponse()->getStatusCode(), 'location' => $e->getResponse()->headers->get('Location')];
  }
  $entry['state'] = rf_state($fs);
  $entry['log'] = RupalFormSample::$log;
  $entry['messages'] = rf_messages();
  // The form cache rows that a rebuild wrote (rolled back below).
  $entry['form_cache'] = [];
  foreach (['form', 'form_state'] as $collection) {
    foreach ($kv_expirable->get($collection)->getAll() as $key => $value) {
      $entry['form_cache'][] = ['collection' => $collection, 'name' => $key, 'expire' => $kv_expirable->get($collection)->expires[$key] ?? NULL, 'value' => $collection === 'form_state' ? rf_enc($value) : NULL];
    }
    $kv_expirable->get($collection)->deleteAll();
  }
  \Drupal::requestStack()->pop();
  }
  finally {
    // A Transaction object that is destroyed without rollBack() COMMITS.
    $txn->rollBack();
    unset($txn);
  }
  $results[] = $entry;
}

// ---------------------------------------------------------------------------
// The two user forms, built for display (anonymous; user_login also as
// admin to get a CSRF token element).
// ---------------------------------------------------------------------------
$switcher = \Drupal::service('account_switcher');
$user_cases = [
  ['name' => 'user_login_form_anonymous', 'class' => \Drupal\user\Form\UserLoginForm::class, 'uid' => 0, 'path' => '/user/login'],
  ['name' => 'user_pass_anonymous', 'class' => \Drupal\user\Form\UserPasswordForm::class, 'uid' => 0, 'path' => '/user/password'],
  ['name' => 'user_login_form_admin', 'class' => \Drupal\user\Form\UserLoginForm::class, 'uid' => 1, 'path' => '/user/login'],
];
foreach ($user_cases as $case) {
  Html::resetSeenIds();
  rf_reset_any_errors();
  if ($case['uid']) {
    $switcher->switchTo(\Drupal::entityTypeManager()->getStorage('user')->load($case['uid']));
  }
  $request = Request::create($case['path'], 'GET');
  $request->setSession($session);
  \Drupal::requestStack()->push($request);
  $form = $form_builder->getForm($case['class']);
  $entry = ['name' => $case['name'], 'form' => rf_enc($form), 'uid' => $case['uid'], 'path' => $case['path']];
  $html_form = $form;
  $entry['html'] = (string) $renderer->renderRoot($html_form);
  $entry['attached'] = rf_enc($html_form['#attached'] ?? NULL);
  $entry['cache'] = rf_enc($html_form['#cache'] ?? NULL);
  if ($case['uid']) {
    $switcher->switchBack();
  }
  \Drupal::requestStack()->pop();
  $entry['messages'] = rf_messages();
  $results[] = $entry;
}

// ---------------------------------------------------------------------------
// Programmatic submissions (FormBuilder::submitForm) of the user forms.
// ---------------------------------------------------------------------------
$submits = [
  ['name' => 'login_empty', 'class' => RupalFormLoginRecorder::class, 'values' => []],
  ['name' => 'login_empty_pass', 'class' => RupalFormLoginRecorder::class, 'values' => ['name' => 'admin']],
  ['name' => 'login_empty_name', 'class' => RupalFormLoginRecorder::class, 'values' => ['pass' => 'x']],
  ['name' => 'login_wrong_pass', 'class' => RupalFormLoginRecorder::class, 'values' => ['name' => 'admin', 'pass' => 'wrong']],
  ['name' => 'login_unknown_user', 'class' => RupalFormLoginRecorder::class, 'values' => ['name' => 'nobody-here', 'pass' => 'admin']],
  ['name' => 'login_too_long_name', 'class' => RupalFormLoginRecorder::class, 'values' => ['name' => str_repeat('n', 61), 'pass' => 'x']],
  ['name' => 'login_whitespace_pass', 'class' => RupalFormLoginRecorder::class, 'values' => ['name' => 'admin', 'pass' => '   ']],
  ['name' => 'login_success', 'class' => RupalFormLoginRecorder::class, 'values' => ['name' => 'admin', 'pass' => 'admin']],
  ['name' => 'login_success_case', 'class' => RupalFormLoginRecorder::class, 'values' => ['name' => 'ADMIN', 'pass' => " admin\n"]],
  ['name' => 'pass_empty', 'class' => \Drupal\user\Form\UserPasswordForm::class, 'values' => []],
  ['name' => 'pass_invalid', 'class' => \Drupal\user\Form\UserPasswordForm::class, 'values' => ['name' => ' bad  name ']],
  ['name' => 'pass_invalid_chars', 'class' => \Drupal\user\Form\UserPasswordForm::class, 'values' => ['name' => 'bad<name>']],
  ['name' => 'pass_too_long', 'class' => \Drupal\user\Form\UserPasswordForm::class, 'values' => ['name' => str_repeat('a', 300)]],
  ['name' => 'pass_unknown', 'class' => \Drupal\user\Form\UserPasswordForm::class, 'values' => ['name' => 'nobody-here']],
  ['name' => 'pass_unknown_mail', 'class' => \Drupal\user\Form\UserPasswordForm::class, 'values' => ['name' => 'nobody@example.com']],
];
foreach ($submits as $case) {
  Html::resetSeenIds();
  rf_reset_any_errors();
  $txn = $db->startTransaction();
  try {
  $request = Request::create('/user/login', 'POST');
  $request->setSession($session);
  \Drupal::requestStack()->push($request);
  $fs = new FormState();
  $fs->setValues($case['values']);
  $entry = ['name' => $case['name'], 'submit' => TRUE, 'class' => $case['class'], 'values_in' => $case['values']];
  try {
    $form_builder->submitForm($case['class'], $fs);
  }
  catch (\Throwable $e) {
    $entry['exception'] = get_class($e) . ': ' . $e->getMessage();
  }
  $entry['state'] = rf_state($fs);
  $entry['messages'] = rf_messages();
  $entry['flood'] = [];
  foreach ($db->query("SELECT event, identifier FROM {flood} ORDER BY fid") as $row) {
    $entry['flood'][] = (array) $row;
  }
  \Drupal::requestStack()->pop();
  }
  finally {
    $txn->rollBack();
    unset($txn);
  }
  $results[] = $entry;
}

// Templates of the hooks the forms use (and their suggestions), default_admin.
$templates = [];
$bases = ['form', 'input', 'form_element', 'form_element_label', 'container', 'fieldset', 'details', 'select', 'textarea', 'checkboxes', 'radios', 'datetime_form', 'datetime_wrapper', 'item_list'];
foreach (\Drupal::service('theme.registry')->get() as $hook => $hinfo) {
  $base = explode('__', (string) $hook)[0];
  if (in_array($base, $bases, TRUE) && isset($hinfo['template'])) {
    $file = (isset($hinfo['path']) ? $hinfo['path'] . '/' : '') . $hinfo['template'] . '.html.twig';
    if (is_file(DRUPAL_ROOT . '/' . $file)) {
      $templates[$file] = TRUE;
    }
  }
}

file_put_contents("$out_dir/forms.json", rf_json([
  'theme' => \Drupal::theme()->getActiveTheme()->getName(),
  'client_ip' => $main->getClientIp(),
  'main_request_uri' => $main->getRequestUri(),
  'templates' => array_keys($templates),
  'cases' => $results,
]));
