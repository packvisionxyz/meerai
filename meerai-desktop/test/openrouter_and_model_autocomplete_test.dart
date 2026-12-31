import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:meerai_desktop/api/protocol_models.dart';
import 'package:meerai_desktop/theme/app_theme.dart';
import 'package:meerai_desktop/ui/shared/profile_default_model_panel.dart';
import 'package:meerai_desktop/ui/shared/provider_model_controls.dart';

Widget _wrap(Widget child) {
  return MaterialApp(
    theme: buildAppTheme(Brightness.light),
    home: Scaffold(body: SizedBox(width: 900, height: 760, child: child)),
  );
}

void main() {
  testWidgets(
    'ModelAutocompleteField filters, ranks prefix matches, autocompletes with Tab, and selects on Enter',
    (tester) async {
      final models = [
        const ModelItem(
          id: 'aion-labs/aion-2.0',
          provider: 'openrouter',
          contextWindowTokens: 131072,
        ),
        const ModelItem(
          id: 'misc/my-deepseek-wrapper',
          provider: 'openrouter',
          contextWindowTokens: 64000,
        ),
        const ModelItem(
          id: 'deepseek/deepseek-v4.1-flash-1214',
          provider: 'openrouter',
          contextWindowTokens: 1000000,
        ),
      ];
      String selected = 'aion-labs/aion-2.0';

      await tester.pumpWidget(
        _wrap(
          StatefulBuilder(
            builder: (context, setState) => ModelAutocompleteField(
              fieldKey: const Key('test-model-autocomplete'),
              models: models,
              value: selected,
              allowCustomValue: true,
              onChanged: (next) => setState(() => selected = next),
            ),
          ),
        ),
      );

      final ranked = filterAndRankModels(models, 'deepseek v4.1');
      expect(ranked.map((m) => m.id).toList(), [
        'deepseek/deepseek-v4.1-flash-1214',
      ]);

      final prefixRanked = filterAndRankModels(models, 'deepseek');
      expect(prefixRanked.first.id, 'deepseek/deepseek-v4.1-flash-1214');

      void expectVerticallyCentered() {
        final fieldCenter = tester
            .getCenter(find.byType(ModelAutocompleteField))
            .dy;
        final textCenter = tester
            .getCenter(
              find.descendant(
                of: find.byKey(const Key('test-model-autocomplete')),
                matching: find.byType(EditableText),
              ),
            )
            .dy;
        expect((textCenter - fieldCenter).abs(), lessThanOrEqualTo(1.5));
      }

      expectVerticallyCentered();

      await tester.tap(find.byKey(const Key('test-model-autocomplete')));
      await tester.pumpAndSettle();
      expectVerticallyCentered();
      await tester.enterText(
        find.byKey(const Key('test-model-autocomplete')),
        'deepseek',
      );
      await tester.pumpAndSettle();

      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.pumpAndSettle();
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();

      expect(selected, 'deepseek/deepseek-v4.1-flash-1214');
    },
  );

  testWidgets(
    'ProfileDefaultModelPanel saves OpenRouter provider extension order and fallbacks',
    (tester) async {
      ProviderExtension? savedExtension;
      String? savedProvider;
      String? savedModel;

      const openRouter = ProviderSummary(
        id: 'openrouter',
        displayName: 'OpenRouter',
        adapter: 'open_router',
        configured: true,
      );
      const catalog = ProvidersCatalog(
        defaultProvider: 'openrouter',
        defaultModel: 'deepseek/deepseek-v4.1-flash-1214',
        providers: [openRouter],
        models: [
          ModelItem(
            id: 'deepseek/deepseek-v4.1-flash-1214',
            provider: 'openrouter',
            contextWindowTokens: 1000000,
          ),
        ],
      );

      await tester.pumpWidget(
        _wrap(
          ProfileDefaultModelPanel(
            title: 'Agent Default Model',
            description: 'Default provider and model.',
            daemonRunning: true,
            fetchCatalog: () async => catalog,
            saveDefaultModel:
                ({
                  required String provider,
                  required String model,
                  String? effort,
                  bool clearEffort = false,
                  double? temperature,
                  bool clearTemperature = false,
                }) async {
                  savedProvider = provider;
                  savedModel = model;
                  return catalog;
                },
            saveProviderExtension: (providerId, extension) async {
              savedExtension = extension;
              return ProvidersCatalog(
                defaultProvider: 'openrouter',
                defaultModel: 'deepseek/deepseek-v4.1-flash-1214',
                providers: [
                  ProviderSummary(
                    id: 'openrouter',
                    displayName: 'OpenRouter',
                    adapter: 'open_router',
                    configured: true,
                    extension: extension,
                  ),
                ],
                models: catalog.models,
              );
            },
          ),
        ),
      );
      await tester.pumpAndSettle();

      final pageScrollable = find
          .descendant(
            of: find.byType(SingleChildScrollView),
            matching: find.byType(Scrollable),
          )
          .first;
      final orderField = find.byKey(
        const Key('profile-default-openrouter-order'),
      );
      await tester.scrollUntilVisible(
        orderField,
        200,
        scrollable: pageScrollable,
      );
      await tester.enterText(orderField, 'anthropic, together, Anthropic');
      await tester.pumpAndSettle();

      final fallbacksSwitch = find.byKey(
        const Key('profile-default-openrouter-fallbacks'),
      );
      await tester.ensureVisible(fallbacksSwitch);
      await tester.tap(fallbacksSwitch);
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('profile-default-save')));
      await tester.pumpAndSettle();

      expect(savedProvider, 'openrouter');
      expect(savedModel, 'deepseek/deepseek-v4.1-flash-1214');
      expect(savedExtension, isA<OpenRouterProviderExtension>());
      final config = (savedExtension! as OpenRouterProviderExtension).config;
      expect(config.order, ['anthropic', 'together']);
      expect(config.allowFallbacks, isFalse);
    },
  );

  testWidgets(
    'EffectiveModelSummaryBar shows resolved inherited values and resets overrides',
    (tester) async {
      const catalog = ProvidersCatalog(
        defaultProvider: 'openrouter',
        defaultModel: 'deepseek/deepseek-v4.1-flash-1214',
        providers: [
          ProviderSummary(
            id: 'openrouter',
            displayName: 'OpenRouter',
            adapter: 'open_router',
            configured: true,
          ),
        ],
        models: [
          ModelItem(
            id: 'deepseek/deepseek-v4.1-flash-1214',
            provider: 'openrouter',
            contextWindowTokens: 1000000,
          ),
        ],
      );

      var resetCount = 0;
      await tester.pumpWidget(
        _wrap(
          Column(
            children: [
              const EffectiveModelSummaryBar(
                catalog: catalog,
                effectiveProviderId: 'openrouter',
                effectiveModelId: 'deepseek/deepseek-v4.1-flash-1214',
                effectiveEffort: 'high',
                isOverride: false,
                inheritedSourceLabel: 'Studio default',
              ),
              EffectiveModelSummaryBar(
                catalog: catalog,
                effectiveProviderId: 'openrouter',
                effectiveModelId: 'deepseek/deepseek-v4.1-flash-1214',
                effectiveEffort: 'low',
                isOverride: true,
                inheritedSourceLabel: 'Studio default',
                onReset: () => resetCount++,
              ),
            ],
          ),
        ),
      );

      expect(find.text('Inherited · Studio default'), findsOneWidget);
      expect(find.text('OpenRouter'), findsNWidgets(2));
      expect(find.text('deepseek/deepseek-v4.1-flash-1214'), findsNWidgets(2));
      expect(find.text('Effort: High'), findsOneWidget);
      expect(find.text('Custom override'), findsOneWidget);
      await tester.tap(find.text('Reset'));
      expect(resetCount, 1);
    },
  );

  testWidgets(
    'ModelAutocompleteField selects model on click on macOS',
    variant: TargetPlatformVariant.only(TargetPlatform.macOS),
    (tester) async {
      const models = [
        ModelItem(
          id: 'aion-labs/aion-2.0',
          provider: 'openrouter',
          contextWindowTokens: 131072,
        ),
        ModelItem(
          id: 'deepseek/deepseek-v4.1-flash-1214',
          provider: 'openrouter',
          contextWindowTokens: 1000000,
        ),
      ];
      var selected = 'aion-labs/aion-2.0';

      await tester.pumpWidget(
        _wrap(
          StatefulBuilder(
            builder: (context, setState) => Center(
              child: SizedBox(
                width: 360,
                child: ModelAutocompleteField(
                  fieldKey: const Key('macos-model-autocomplete'),
                  models: models,
                  value: selected,
                  onChanged: (next) => setState(() => selected = next),
                ),
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.byKey(const Key('macos-model-autocomplete')));
      await tester.pumpAndSettle();

      final targetOption = find.text('deepseek/deepseek-v4.1-flash-1214');
      expect(targetOption, findsOneWidget);

      await tester.tap(targetOption);
      await tester.pumpAndSettle();

      expect(selected, 'deepseek/deepseek-v4.1-flash-1214');
      expect(find.text('deepseek/deepseek-v4.1-flash-1214'), findsNothing);
      final field = tester.widget<TextField>(
        find.byKey(const Key('macos-model-autocomplete')),
      );
      expect(
        field.controller?.text,
        'deepseek/deepseek-v4.1-flash-1214 · 1M',
      );
    },
  );

  testWidgets(
    'ProfileDefaultModelPanel probes custom OpenAI provider and saves max context window',
    (tester) async {
      var probedProvider = '';
      String? savedCtxProvider;
      String? savedCtxModel;
      int? savedCtxTokens;

      const customProvider = ProviderSummary(
        id: 'openkodo',
        displayName: 'OpenKodo',
        adapter: 'openai',
        baseUrl: 'https://api.example.com/v1/',
        configured: true,
        isCustom: true,
      );
      const initialCatalog = ProvidersCatalog(
        defaultProvider: 'openkodo',
        defaultModel: 'kimi-k3.2-flash',
        providers: [customProvider],
        models: [
          ModelItem(id: 'kimi-k3.2-flash', provider: 'openkodo'),
        ],
      );
      const probedCatalog = ProvidersCatalog(
        defaultProvider: 'openkodo',
        defaultModel: 'kimi-k3.2-flash',
        providers: [customProvider],
        models: [
          ModelItem(
            id: 'deepseek-v4.1-flash-1214',
            provider: 'openkodo',
            contextWindowTokens: 1000000,
          ),
          ModelItem(id: 'kimi-k3.2-flash', provider: 'openkodo'),
        ],
      );

      await tester.pumpWidget(
        _wrap(
          ProfileDefaultModelPanel(
            title: 'Agent Default Model',
            description: 'Default provider and model.',
            daemonRunning: true,
            fetchCatalog: () async => initialCatalog,
            saveDefaultModel: ({
              required String provider,
              required String model,
              String? effort,
              bool clearEffort = false,
              double? temperature,
              bool clearTemperature = false,
            }) async => probedCatalog,
            probeProviderModels: (providerId) async {
              probedProvider = providerId;
              return const ProviderProbeResult(
                providerId: 'openkodo',
                reachable: true,
                models: [
                  ProbedModel(id: 'deepseek-v4.1-flash-1214'),
                  ProbedModel(id: 'kimi-k3.2-flash'),
                ],
                providers: probedCatalog,
              );
            },
            setModelContextWindow: (providerId, model, tokens) async {
              savedCtxProvider = providerId;
              savedCtxModel = model;
              savedCtxTokens = tokens;
              return ProvidersCatalog(
                defaultProvider: 'openkodo',
                defaultModel: model,
                providers: const [customProvider],
                models: [
                  ModelItem(
                    id: model,
                    provider: providerId,
                    contextWindowTokens: tokens,
                  ),
                ],
              );
            },
          ),
        ),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('profile-default-probe-models')));
      await tester.pumpAndSettle();
      expect(probedProvider, 'openkodo');
      expect(find.text('Probed 2 models.'), findsOneWidget);

      await tester.enterText(
        find.byKey(const Key('profile-default-context-window')),
        '256K',
      );
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const Key('profile-default-save')));
      await tester.pumpAndSettle();

      expect(savedCtxProvider, 'openkodo');
      expect(savedCtxModel, 'kimi-k3.2-flash');
      expect(savedCtxTokens, 262144);
    },
  );

  testWidgets(
    'ModelAutocompleteField expands dropdown beyond narrow field within viewport',
    (tester) async {
      const longId = 'accounts/fireworks/models/deepseek-v4p1-flash-1214';
      const models = [
        ModelItem(
          id: longId,
          provider: 'fireworks',
          contextWindowTokens: 1048576,
          supportsReasoning: true,
          supportsTools: true,
        ),
      ];

      await tester.pumpWidget(
        _wrap(
          Align(
            alignment: Alignment.topRight,
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: SizedBox(
                width: 280,
                child: ModelAutocompleteField(
                  fieldKey: const Key('narrow-long-model-autocomplete'),
                  models: models,
                  value: longId,
                  onChanged: (_) {},
                ),
              ),
            ),
          ),
        ),
      );

      await tester.tap(find.byKey(const Key('narrow-long-model-autocomplete')));
      await tester.pumpAndSettle();

      final listRect = tester.getRect(find.byType(ListView));
      expect(listRect.width, greaterThan(280));
      expect(listRect.left, greaterThanOrEqualTo(12));
      expect(listRect.right, lessThanOrEqualTo(900 - 12));

      final gesture = await tester.createGesture(kind: PointerDeviceKind.mouse);
      await gesture.addPointer(location: Offset.zero);
      await gesture.moveTo(tester.getCenter(find.text(longId)));
      await tester.pump(const Duration(milliseconds: 400));
      expect(tester.takeException(), isNull);
    },
  );
}
