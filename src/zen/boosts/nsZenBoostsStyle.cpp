/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/. */

#include "nsZenBoostsStyle.h"
#include "ZenLiteRustFFI.h"

#include "mozilla/Base64.h"

namespace zen::detail {

namespace {

constexpr auto kStyleSheetDataPrefix = "data:text/css;charset=utf-8;base64,"_ns;

constexpr auto kFocusRules = R"CSS( {
  width: fit-content !important;
  max-width: 70vw !important;
  width: 100% !important;

  html:has(&) {
    overflow: auto !important;
    height: auto !important;

    body {
      display: flex !important;
      flex-direction: column !important;
      align-items: safe center !important;
      justify-content: safe center !important;
      box-sizing: border-box !important;
      min-height: 100vh !important;
      height: auto !important;
      overflow: visible !important;
      margin: 0 !important;
      padding: 48px 0 !important;
    }
  }

  html:has(&) body *:has(&) {
    display: contents !important;
  }

  html:has(&) body *:not(&, & *, :has(&)) {
    display: none !important;
  }
}

)CSS"_ns;

static bool HasNonWhitespace(const nsACString& aString) {
  for (const char* c = aString.BeginReading(); c != aString.EndReading(); ++c) {
    if (*c != ' ' && *c != '\t' && *c != '\n' && *c != '\r' && *c != '\f') {
      return true;
    }
  }
  return false;
}

}  // namespace

nscolor BuildAccentColor(float aHueDeg, const nsZenBoost& aBoost) {
  return zen_lite_build_accent_color(aHueDeg, aBoost.saturation,
                                     aBoost.brightness, aBoost.contrast);
}

float HueOfColor(nscolor aColor) { return zen_lite_hue_of_color(aColor); }

nsCString BuildStyleRules(const nsZenBoostStyle& aStyle) {
  nsCString css;

  if (!aStyle.zapSelectors.IsEmpty()) {
    css.AppendLiteral("/* Zen-Zaps */\n");
    for (const nsCString& selector : aStyle.zapSelectors) {
      css.Append(selector);
      css.AppendLiteral(
          ":not([zen-zap-unhide]){ display: none !important; }\n");
    }
    css.Append('\n');
  }

  if (!aStyle.focusSelectors.IsEmpty()) {
    css.AppendLiteral("/* Zen-Focus */\n:is(");
    bool first = true;
    for (const nsCString& selector : aStyle.focusSelectors) {
      if (!first) {
        css.AppendLiteral(", ");
      }
      first = false;
      css.Append(selector);
    }
    css.Append(')');
    css.Append(kFocusRules);
  }

  const bool hasFontFamily = !aStyle.fontFamily.IsEmpty();
  const bool hasTextTransform = !aStyle.textTransform.IsEmpty() &&
                                !aStyle.textTransform.EqualsLiteral("none");
  if (hasFontFamily || hasTextTransform) {
    css.AppendLiteral(
        "/* Text Format */\n"
        "body *:not(.google-symbols, gf-load-icon-font, mat-icon, "
        ".google-material-icons) {\n");
    if (hasFontFamily) {
      css.AppendLiteral("font-family: ");
      css.Append(aStyle.fontFamily);
      css.AppendLiteral(" !important;\n");
    }
    if (hasTextTransform) {
      css.AppendLiteral("text-transform: ");
      css.Append(aStyle.textTransform);
      css.AppendLiteral(" !important;\n");
    }
    css.AppendLiteral("}\n");
  }

  if (HasNonWhitespace(aStyle.customCSS)) {
    css.AppendLiteral("/* USER CSS */\n");
    css.Append(aStyle.customCSS);
    css.Append('\n');
  }

  return css;
}

nsCString BuildStyleSheetURI(const nsZenBoostStyle& aStyle) {
  const nsCString rules = BuildStyleRules(aStyle);
  nsCString spec;
  if (rules.IsEmpty()) {
    return spec;
  }
  nsAutoCString encoded;
  if (NS_FAILED(mozilla::Base64Encode(rules, encoded))) {
    return spec;
  }
  spec.Append(kStyleSheetDataPrefix);
  spec.Append(encoded);
  return spec;
}

}  // namespace zen::detail
