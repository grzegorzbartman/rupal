<?php

/**
 * @file
 * Golden fixtures for the Rupal port of the core `link` module.
 *
 * Run (see generate.sh): copy this file to /home/dev/rupal-ref/rupal-spikes/link/
 * and run `ddev exec php rupal-spikes/link/generate.php > link.json` in the
 * reference site (Drupal 12.0.0-rc1, PHP 8.5, theme default_admin).
 *
 * Output: one JSON document with the sections described in
 * modules/link/tests/fixtures/README.md. Nothing is saved to the database.
 */

use Drupal\Core\DrupalKernel;
use Drupal\Core\Field\BaseFieldDefinition;
use Drupal\Core\Link;
use Drupal\Core\Render\RenderContext;
use Drupal\Core\Session\AnonymousUserSession;
use Drupal\Component\Utility\UrlHelper;
use Drupal\link\AttributeXss;
use Drupal\link\Plugin\Field\FieldType\LinkItem;
use Drupal\link\Plugin\Field\FieldWidget\LinkWidget;
use Drupal\node\Entity\Node;
use Drupal\user\Entity\User;
use Symfony\Component\HttpFoundation\Request;

chdir('/var/www/html/web');
$autoloader = require 'autoload.php';
$request = Request::create('/', 'GET', [], [], [], [
  'SCRIPT_NAME' => '/index.php',
  'SCRIPT_FILENAME' => '/var/www/html/web/index.php',
]);
$kernel = DrupalKernel::createFromRequest($request, $autoloader, 'prod');
$kernel->boot();
$kernel->preHandle($request);
\Drupal::service('request_stack')->push($request);

$switcher = \Drupal::service('account_switcher');
$admin = User::load(1);
$anonymous = new AnonymousUserSession();
$switcher->switchTo($admin);

$out = [];
$out['allowed_protocols'] = UrlHelper::getAllowedProtocols();
$out['node_1_label'] = Node::load(1)?->label();

// ---------------------------------------------------------------------------
// Widget URI conversion.
// ---------------------------------------------------------------------------
$display = \Closure::bind(fn($u) => static::getUriAsDisplayableString($u), NULL, LinkWidget::class);
$entered = \Closure::bind(fn($s) => static::getUserEnteredStringAsUri($s), NULL, LinkWidget::class);
$display_inputs = [
  'internal:/', 'internal:/#foo', 'internal:/?a=1', 'internal:/node/1', 'internal:/node/1?x=1#y',
  'internal:?a=1', 'internal:#frag', 'internal:/<front>', 'entity:node/1', 'entity:node/999999',
  'entity:user/1', 'route:<nolink>', 'route:<none>', 'route:<button>', 'route:<front>',
  'route:entity.node.canonical;node=1', 'https://example.com', 'https://example.com/a?b=c#d',
  'mailto:a@b.c', 'base:foo', '//example.com',
];
foreach ($display_inputs as $in) {
  $out['widget_display'][] = ['uri' => $in, 'display' => $display($in)];
}
$entered_inputs = [
  '', '  ', '0', '/node/1', ' /node/1 ', 'node/1', '?a=1', '#frag', '<front>', '<front>#foo',
  '<front>?a=1', '<nolink>', '<none>', '<button>', ' <nolink>', 'Title (1)', 'Some title (42)',
  'x(1)', 'a (b) (7)', 'https://example.com', ' https://example.com ', 'mailto:a@b.c', 'foo:bar',
  'example.com', 'route:<nolink>', 'entity:node/1', 'internal:/x', '//example.com', '/a:b',
];
foreach ($entered_inputs as $in) {
  $out['widget_entered'][] = ['input' => $in, 'uri' => $entered($in)];
}

// ---------------------------------------------------------------------------
// LinkItem: settings, schema, properties, isEmpty, getTitle.
// ---------------------------------------------------------------------------
$def = BaseFieldDefinition::create('link')->setName('field_link')->setTargetEntityTypeId('node');
$out['item']['default_field_settings'] = LinkItem::defaultFieldSettings();
$out['item']['default_storage_settings'] = LinkItem::defaultStorageSettings();
$out['item']['main_property'] = LinkItem::mainPropertyName();
$out['item']['schema'] = LinkItem::schema($def);
$props = [];
foreach (LinkItem::propertyDefinitions($def) as $name => $p) {
  $props[] = [
    'name' => $name,
    'type' => $p->getDataType(),
    'computed' => $p->isComputed(),
    'read_only' => $p->isReadOnly(),
    'internal' => $p->isInternal(),
  ];
}
$out['item']['properties'] = $props;
$out['item']['field_type'] = \Drupal::service('plugin.manager.field.field_type')->getDefinition('link');
unset($out['item']['field_type']['class'], $out['item']['field_type']['provider'], $out['item']['field_type']['list_class']);
$out['item']['field_type'] = json_decode(json_encode($out['item']['field_type']), TRUE);

$node = Node::create(['type' => 'article', 'title' => 'Link fixture host']);
// Each item list needs its own field name: the validator remembers what it
// validated for a (parent, name) pair, so a second definition with the same
// name and other settings reports no violations.
$make_items = function (array $settings, array $values) use ($node) {
  static $n = 0;
  $name = 'field_link_' . $n++;
  $def = BaseFieldDefinition::create('link')
    ->setName($name)
    ->setLabel('Link field')
    ->setTargetEntityTypeId('node')
    ->setCardinality(BaseFieldDefinition::CARDINALITY_UNLIMITED)
    ->setSettings($settings);
  return \Drupal::typedDataManager()->create($def, $values, $name, $node->getTypedData());
};
$empty_cases = [NULL, '', '0', 'x', 'internal:/', ['uri' => NULL, 'title' => 'T'], ['title' => 'T'], ['uri' => '', 'title' => 'T']];
foreach ($empty_cases as $v) {
  $items = $make_items([], [$v]);
  $item = $items->get(0);
  $out['item']['is_empty'][] = [
    'value' => $v,
    'is_empty' => $item->isEmpty(),
    'get_value' => $item->getValue(),
  ];
}
foreach ([NULL, '', '0', 'x', ' '] as $t) {
  $item = $make_items([], [['uri' => 'https://example.com', 'title' => $t]])->get(0);
  $out['item']['get_title'][] = ['title' => $t, 'get_title' => $item->getTitle()];
}
$options_cases = [[], ['attributes' => ['class' => ['a', 'b'], 'rel' => 'x']], ['query' => ['a' => '1'], 'fragment' => 'f']];
foreach ($options_cases as $o) {
  $out['item']['options_serialized'][] = ['options' => $o, 'serialized' => bin2hex(serialize($o))];
}

// ---------------------------------------------------------------------------
// Url::fromUri() and the routing facts the Rust fake router needs.
// ---------------------------------------------------------------------------
$uris = [
  'http://www.example.com/content/articles/archive?author=John&year=2012#com',
  'https://example.com', 'https://example.com/a b', 'HTTPS://EXAMPLE.COM', 'ftp://example.com/x',
  'mailto:me@example.com', 'tel:+123', 'javascript:alert(1)', 'data:text/plain,hi',
  '//example.com/x', 'foo:bar', 'irc://irc.example.com', 'https://example.com/?a[]=1#f',
  'internal:/', 'internal:/node/1', 'internal:/node/1?x=1#y', 'internal:/admin', 'internal:/admin/config',
  'internal:/does-not-exist', 'internal:/does not exist', 'internal:#net', 'internal:?a[]=1&a[]=2',
  'internal:?b[0]=1&b[1]=2', 'internal:?c[]=1&d=3&c[]=2', 'internal:?e[f][g]=h', 'internal:?i[j[k]]=l',
  'internal:?x=1&x=2', 'internal:?z[0]=1&z[0]=2', 'internal:?a=1&b', 'internal:?a+b=c%20d', 'internal:',
  'internal:foo', 'internal://example.com', 'internal:/user/login', 'internal:/node/999999',
  'internal:/node/1/edit', 'internal:/<front>', 'internal:/node/add',
  'entity:node/1', 'entity:node/999999', 'entity:node/', 'entity:user/1', 'entity:node/1?a=1#b',
  'route:<none>', 'route:<nolink>', 'route:<button>', 'route:<front>', 'route:entity.node.canonical;node=1',
  'route:entity.node.canonical', 'route:system.admin', 'route:does.not.exist',
  'route:entity.node.canonical;node=abc', 'route:', 'route:<nolink>#x',
  'base:robots.txt', 'base:1', 'base:/foo/bar', 'base:a b',
  'no-scheme', '/no-scheme', '', 'http://', 'http:///x',
];
$route_facts = [];
foreach ($uris as $uri) {
  $row = ['uri' => $uri];
  try {
    $url = \Drupal\Core\Url::fromUri($uri);
    $row['external'] = $url->isExternal();
    $row['routed'] = $url->isRouted();
    if ($url->isRouted()) {
      $row['route_name'] = $url->getRouteName();
      $row['route_parameters'] = (object) $url->getRouteParameters();
      $key = $url->getRouteName() . '|' . json_encode((object) $url->getRouteParameters());
      if (!isset($route_facts[$key])) {
        $fact = ['route_name' => $url->getRouteName(), 'route_parameters' => (object) $url->getRouteParameters()];
        try {
          $fact['path'] = \Drupal\Core\Url::fromRoute($url->getRouteName(), $url->getRouteParameters())->toString();
        }
        catch (\Throwable $e) {
          $fact['error'] = (new \ReflectionClass($e))->getShortName();
        }
        $switcher->switchTo($anonymous);
        $fact['access_anonymous'] = \Drupal\Core\Url::fromRoute($url->getRouteName(), $url->getRouteParameters())->access();
        $switcher->switchBack();
        $route_facts[$key] = $fact;
      }
    }
    else {
      $row['unrouted_uri'] = $url->getUri();
    }
    $row['options'] = (object) $url->getOptions();
    try {
      $row['string'] = $url->toString();
    }
    catch (\Throwable $e) {
      $row['string_error'] = (new \ReflectionClass($e))->getShortName();
    }
  }
  catch (\InvalidArgumentException $e) {
    $row['error'] = $e->getMessage();
  }
  $out['urls'][] = $row;
}
// Path matching facts: PathValidator::getUrlIfValidWithoutAccessCheck().
$paths = ['node/1', 'admin', 'admin/config', 'does-not-exist', 'does not exist', 'user/login', 'node/999999', 'node/1/edit', '<front>', 'node/add'];
foreach ($paths as $p) {
  $url = \Drupal::pathValidator()->getUrlIfValidWithoutAccessCheck($p);
  $out['path_matches'][] = $url
    ? ['path' => $p, 'route_name' => $url->getRouteName(), 'route_parameters' => (object) $url->getRouteParameters()]
    : ['path' => $p, 'route_name' => NULL];
}
// Routes that hook_help() links to.
foreach (['field', 'field_ui'] as $name) {
  $route_facts['help.page|' . $name] = [
    'route_name' => 'help.page',
    'route_parameters' => (object) ['name' => $name],
    'path' => \Drupal\Core\Url::fromRoute('help.page', ['name' => $name])->toString(),
    'access_anonymous' => FALSE,
  ];
}
$out['route_facts'] = array_values($route_facts);

// ---------------------------------------------------------------------------
// Constraint violations.
// ---------------------------------------------------------------------------
$constraint_values = [
  ['uri' => 'https://example.com'],
  ['uri' => 'internal:/node/1'],
  ['uri' => 'internal:/admin'],
  ['uri' => 'internal:/does-not-exist'],
  ['uri' => 'entity:node/1'],
  ['uri' => 'route:<nolink>'],
  ['uri' => 'route:does.not.exist'],
  ['uri' => 'route:entity.node.canonical;node=abc'],
  ['uri' => 'route:entity.node.canonical'],
  ['uri' => 'javascript:alert(1)'],
  ['uri' => 'data:text/plain,hi'],
  ['uri' => 'mailto:me@example.com'],
  ['uri' => 'foo:bar'],
  ['uri' => 'no-scheme'],
  ['uri' => 'internal:foo'],
  ['uri' => 'entity:node/'],
  ['uri' => '//example.com/x'],
  ['uri' => 'https://example.com', 'title' => ''],
  ['uri' => 'https://example.com', 'title' => 'Text'],
  ['uri' => '', 'title' => ''],
  ['uri' => '', 'title' => 'Only text'],
  ['uri' => 'internal:/node/999999'],
];
$constraint_settings = [
  ['link_type' => 17, 'title' => 1],
  ['link_type' => 1, 'title' => 1],
  ['link_type' => 16, 'title' => 1],
  ['link_type' => 17, 'title' => 2],
  ['link_type' => 17, 'title' => 0],
];
$link_constraints = ['LinkTypeConstraint', 'LinkAccessConstraint', 'LinkExternalProtocolsConstraint', 'LinkNotExistingInternalConstraint', 'LinkTitleRequiredConstraint'];
foreach (['admin' => $admin, 'anonymous' => $anonymous] as $user_name => $account) {
  $switcher->switchTo($account);
  foreach ($constraint_settings as $settings) {
    foreach ($constraint_values as $value) {
      if ($user_name === 'anonymous' && $settings !== $constraint_settings[0]) {
        continue;
      }
      $items = $make_items($settings, [$value]);
      $violations = [];
      foreach ($items->validate() as $v) {
        $class = (new \ReflectionClass($v->getConstraint()))->getShortName();
        $violations[] = [
          'constraint' => $class,
          'path' => $v->getPropertyPath(),
          'message' => (string) $v->getMessage(),
          'link_module' => in_array($class, $link_constraints, TRUE),
        ];
      }
      $out['constraints'][] = ['user' => $user_name, 'settings' => $settings, 'value' => $value, 'violations' => $violations];
    }
  }
  $switcher->switchBack();
}

// ---------------------------------------------------------------------------
// Formatters.
// ---------------------------------------------------------------------------
$formatter_values = [
  ['uri' => 'http://www.example.com/content/articles/archive?author=John&year=2012#com'],
  ['uri' => 'http://www.example.org/content/articles/archive?author=John&year=2012#org', 'title' => 'A very long & strange example title that could break the nice layout of the site'],
  ['uri' => 'internal:#net', 'title' => 'Fragment only'],
  ['uri' => 'internal:?a[]=1&a[]=2'],
  ['uri' => 'internal:?b[0]=1&b[1]=2'],
  ['uri' => 'internal:?c[]=1&d=3&c[]=2'],
  ['uri' => 'internal:?e[f][g]=h'],
  ['uri' => 'internal:?i[j[k]]=l'],
  ['uri' => 'internal:?x=1&x=2'],
  ['uri' => 'internal:?z[0]=1&z[0]=2'],
  ['uri' => 'route:<none>'],
  ['uri' => 'route:<none>', 'title' => 'Title, no link'],
  ['uri' => 'route:<nolink>'],
  ['uri' => 'route:<nolink>', 'title' => 'Title, no link'],
  ['uri' => 'route:<button>'],
  ['uri' => 'route:<button>', 'title' => 'Title, button'],
  ['uri' => 'internal:?b[0]=9&b[1]=8'],
  ['uri' => 'http://www.example.com/content/articles/archive?author=John&year=2012&month=february#com', 'title' => 'Longer than 80 characters'],
  ['uri' => 'internal:/', 'title' => '<b>Bold</b> & "quoted"'],
  ['uri' => 'internal:/node/1'],
  ['uri' => 'entity:node/1', 'title' => 'Node one'],
  ['uri' => 'internal:/does-not-exist?q=a b#frag'],
  ['uri' => 'https://example.com/ünïcödé-päth-that-is-quite-long', 'title' => 'Ünïcödé títle that is longer than fifteen'],
  ['uri' => 'https://example.com', 'title' => 'With attributes', 'options' => ['attributes' => ['class' => ['x', 'y'], 'onclick' => 'alert(1)', 'data-a' => 'javascript:b', 'href' => 'javascript:c']]],
  ['uri' => 'https://example.com', 'options' => ['query' => ['k' => 'v'], 'fragment' => 'top']],
  ['uri' => 'mailto:me@example.com', 'title' => 'Mail'],
  ['uri' => 'internal:/admin', 'title' => 'Admin'],
  ['uri' => 'not a uri'],
  ['uri' => 'https://example.com', 'title' => 'Go to [node:title] [bogus:x] [not a token]'],
];
$formatter_cases = [
  ['link', []],
  ['link', ['trim_length' => 15]],
  ['link', ['trim_length' => '']],
  ['link', ['trim_length' => 1]],
  ['link', ['url_only' => TRUE]],
  ['link', ['url_only' => TRUE, 'url_plain' => TRUE]],
  ['link', ['url_plain' => TRUE]],
  ['link', ['rel' => 'nofollow']],
  ['link', ['target' => '_blank']],
  ['link', ['rel' => 'nofollow', 'target' => '_blank', 'trim_length' => 30]],
  ['link_separate', []],
  ['link_separate', ['trim_length' => 15]],
  ['link_separate', ['rel' => 'nofollow', 'target' => '_blank']],
  ['link_separate', ['trim_length' => '', 'url_only' => TRUE]],
];
$formatter_manager = \Drupal::service('plugin.manager.field.formatter');
$renderer = \Drupal::service('renderer');
$twig = \Drupal::service('twig');
$module_template = $twig->load('core/modules/link/templates/link-formatter-link-separate.html.twig');
$items = $make_items(['link_type' => 17, 'title' => 1], $formatter_values);
foreach ($formatter_cases as [$id, $settings]) {
  $formatter = $formatter_manager->createInstance($id, [
    'field_definition' => $items->getFieldDefinition(),
    'settings' => $settings,
    'label' => 'hidden',
    'view_mode' => 'default',
    'third_party_settings' => [],
  ]);
  $case = [
    'formatter' => $id,
    'settings' => (object) $settings,
    'effective_settings' => $formatter->getSettings(),
    'summary' => array_map('strval', $formatter->settingsSummary()),
    'items' => [],
  ];
  $elements = $formatter->viewElements($items, 'en');
  foreach ($formatter_values as $delta => $value) {
    $element = $elements[$delta];
    $row = ['value' => $value, 'html' => (string) $renderer->renderInIsolation($element)];
    if ($id === 'link_separate') {
      $row['html_module_template'] = $renderer->executeInRenderContext(new RenderContext(), fn() => $module_template->render([
        'title' => $element['#title'],
        'link' => Link::fromTextAndUrl($element['#url_title'], $element['#url'])->toString(),
      ]));
    }
    $case['items'][] = $row;
  }
  $out['formatters'][] = $case;
}
$widget = \Drupal::service('plugin.manager.field.widget')->createInstance('link_default', [
  'field_definition' => $items->getFieldDefinition(),
  'settings' => [],
  'third_party_settings' => [],
]);
$out['widget_default_settings'] = $widget->getSettings();
foreach ([[], ['placeholder_url' => 'u'], ['placeholder_title' => 't'], ['placeholder_url' => 'u', 'placeholder_title' => 't']] as $s) {
  $w = \Drupal::service('plugin.manager.field.widget')->createInstance('link_default', [
    'field_definition' => $items->getFieldDefinition(),
    'settings' => $s,
    'third_party_settings' => [],
  ]);
  $out['widget_summary'][] = ['settings' => (object) $s, 'summary' => array_map('strval', $w->settingsSummary())];
}

// ---------------------------------------------------------------------------
// Widget element validation.
// ---------------------------------------------------------------------------
$validate_uri = \Closure::bind(fn($e, $fs) => static::validateUriElement($e, $fs, []), NULL, LinkWidget::class);
$validate_title = \Closure::bind(function ($e, $fs) {
  static::validateTitleNoLink($e, $fs, []);
}, NULL, LinkWidget::class);
foreach (['/node/1', '?a', '#b', '<front>', '<front>x', 'node/1', 'example.com', 'https://example.com', 'Title (1)', '<nolink>', 'foo:bar', ' /x'] as $value) {
  foreach ([1, 16, 17] as $link_type) {
    $form_state = new \Drupal\Core\Form\FormState();
    $element = ['#value' => $value, '#link_type' => $link_type, '#parents' => ['uri'], '#title' => 'URL'];
    $validate_uri($element, $form_state);
    $errors = array_map('strval', $form_state->getErrors());
    $out['widget_validate_uri'][] = ['value' => $value, 'link_type' => $link_type, 'error' => $errors ? reset($errors) : NULL, 'stored' => $form_state->getValue(['uri'])];
  }
}
foreach ([['', ''], ['', 'T'], ['/x', ''], ['/x', 'T']] as [$uri, $title]) {
  $form_state = new \Drupal\Core\Form\FormState();
  $element = [
    'uri' => ['#value' => $uri, '#title' => 'URL', '#parents' => ['uri']],
    'title' => ['#value' => $title, '#title' => 'Link text', '#parents' => ['title']],
  ];
  $validate_title($element, $form_state);
  $errors = array_map('strval', $form_state->getErrors());
  $out['widget_validate_title'][] = ['uri' => $uri, 'title' => $title, 'error' => $errors ? reset($errors) : NULL];
}

// ---------------------------------------------------------------------------
// The computed resolvable_uri property (LinkResolvableUriComputed, onChange()).
// ---------------------------------------------------------------------------
foreach (['/node/1', '/node/1?x=1&y[]=2#frag', '/does-not-exist', 'https://example.com/a?b=c#d', '/', '?q=1', '#only'] as $resolvable) {
  $item = $make_items([], [['resolvable_uri' => $resolvable]])->get(0);
  $out['resolvable_set'][] = ['resolvable_uri' => $resolvable, 'value' => $item->getValue()];
}
foreach (['internal:/node/1', 'entity:node/1', 'https://example.com', 'internal:/node/1?x=1#y', 'route:<nolink>', 'internal:/does-not-exist'] as $uri) {
  $item = $make_items([], [['uri' => $uri]])->get(0);
  $out['resolvable_get'][] = ['uri' => $uri, 'resolvable_uri' => $item->get('resolvable_uri')->getValue()];
}

// ---------------------------------------------------------------------------
// hook_help().
// ---------------------------------------------------------------------------
$hooks = new \Drupal\link\Hook\LinkHooks();
$route_match = \Drupal::routeMatch();
$out['help'] = [
  'help.page.link' => $hooks->help('help.page.link', $route_match),
  'system.admin' => $hooks->help('system.admin', $route_match),
  'field_ui_enabled' => \Drupal::moduleHandler()->moduleExists('field_ui'),
];

// ---------------------------------------------------------------------------
// AttributeXss (data provider of AttributeXssTest plus extra cases).
// ---------------------------------------------------------------------------
$xss_cases = [
  ['class' => ['foo', 'bar'], 'data-biscuit' => TRUE],
  ['class' => ['foo', 'bar'], 'selected' => ''],
  ['class' => ['foo', 'bar'], '' => 'live', '  ' => TRUE],
  ['' => 'live', '  ' => TRUE],
  ['class' => ['foo', 'bar'], 'selected href' => 'http://example.com'],
  ['class' => ['foo', 'bar'], 'selected onclick href' => 'http://example.com'],
  ['class' => ['foo', 'bar'], 'data-how-good' => "It's the bee's knees"],
  ['class' => ['foo', 'bar'], 'selected  onclick href' => 'http://example.com'],
  ['selected  onclick href' => 'http://example.com', 'class' => ['foo', 'bar']],
  ['class' => ['foo', 'bar'], 'selected' => 'selected', 'href' => 'http://example.com'],
  ['class' => ['foo', 'bar'], 'selected' => 'selected', 'href' => 'javascript:alert()'],
  ['class' => ['foo', 'bar'], 'selected href' => 'javascript:alert()'],
  ['class' => ['foo', 'bar'], 'selected href' => 'javascript:alert()', 'href' => 'http://example.com'],
  ['class' => ['foo', 'bar'], 'href' => urlencode('some file.pdf')],
  ['class' => ['foo', 'bar'], 'href' => 'some file.pdf'],
  ['class' => ['foo', 'bar'], 'onclick' => 'alert("whoop");'],
  ['class' => ['foo', 'bar'], 'src' => 'javascript:alert("whoop");'],
  ['rel' => 'nofollow', 'target' => '_blank'],
  ['title' => 'a <b> & "c"', 'style' => 'color:red', 'hx-get' => '/x', 'data-hx-x' => 'y'],
  ['href' => 'JaVaScRiPt:alert(1)', 'alt' => 'javascript:ok', 'data-x' => 'javascript:ok'],
  ['data-x' => FALSE, 'checked' => TRUE],
  ['href' => 'java&#115;cript:alert(1)'],
  ['title' => '&amp; &lt; &eacute;'],
];
foreach ($xss_cases as $in) {
  $out['attribute_xss'][] = ['input' => (object) $in, 'output' => (object) AttributeXss::sanitizeAttributes($in)];
}

echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION), "\n";
