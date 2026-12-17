#!/usr/bin/env bash
# Shared by the publish and release-charts workflow tasks. Source it through
# MISE_PROJECT_ROOT and call publish_chart.

# publish_chart <name> [<version> <app-version>]
#
# Package the named chart, annotated with the commit it was built from, and
# push it unless the OCI registry already has that version. With a version and
# app version, stamp them on the chart and its file:// subcharts first,
# otherwise publish the committed chart as is.
publish_chart() {
  : "${CHARTS_REGISTRY:?set CHARTS_REGISTRY, e.g. oci://ghcr.io/trogonstack/charts/atlas}"
  local usage="usage: publish_chart <name> [<version> <app-version>]"
  local name="${1:?$usage}"
  local stamped
  case "$#" in
    1)
      stamped=false
      CHART_VERSION="$(yq '.version' "$MISE_PROJECT_ROOT/devops/helm/charts/$name/Chart.yaml")"
      ;;
    3)
      stamped=true
      CHART_VERSION="$2"
      export CHART_APP_VERSION="$3"
      ;;
    *)
      echo "$usage" >&2
      return 1
      ;;
  esac
  export CHART_VERSION

  local lookup
  if lookup="$(helm show chart "$CHARTS_REGISTRY/$name" --version "$CHART_VERSION" 2>&1 >/dev/null)"; then
    echo "skipping $name $CHART_VERSION (already published)" >&2
    return 0
  fi
  # GHCR answers "denied" for a package that does not exist yet; any other
  # failure could hide a published version, and pushing would overwrite it.
  if ! grep -qE ': not found$|: denied: ' <<<"$lookup"; then
    echo "$lookup" >&2
    return 1
  fi

  local work
  work="$(mktemp -d)"
  # shellcheck disable=SC2064 # expand now: work is local and gone by EXIT
  trap "rm -rf '$work'" EXIT
  cp -R "$MISE_PROJECT_ROOT/devops/helm/charts" "$work/charts"
  local chart="$work/charts/$name"

  if "$stamped"; then
    _publish_chart_stamp "$chart"
    local dependency
    while IFS= read -r dependency; do
      _publish_chart_stamp "$chart/$dependency"
    done < <(yq '.dependencies[] | select(.repository == "file://*") | .repository | sub("^file://", "")' "$chart/Chart.yaml")

    if yq -e '.dependencies' "$chart/Chart.yaml" >/dev/null 2>&1; then
      yq -i '(.dependencies[] | select(.repository == "file://*") | .version) = strenv(CHART_VERSION)' "$chart/Chart.yaml"
    fi
  fi

  CHART_REVISION="$(git -C "$MISE_PROJECT_ROOT" rev-parse HEAD)"
  export CHART_REVISION
  yq -i '.annotations["org.opencontainers.image.revision"] = strenv(CHART_REVISION)' "$chart/Chart.yaml"

  if yq -e '.dependencies' "$chart/Chart.yaml" >/dev/null 2>&1; then
    helm dependency build "$chart" >/dev/null
  fi

  echo "publishing $name $CHART_VERSION" >&2
  helm package "$chart" --destination "$work" >/dev/null

  # GHCR can answer "not found" when helm tags the manifest it just pushed by
  # digest, leaving an untagged version behind. Pushing the same package again
  # is safe: it produces the same manifest digest, so a retry only adds the
  # missing tag and never moves it.
  local attempts=5 delay=5 attempt
  for ((attempt = 1; ; attempt++)); do
    if helm push "$work/$name-$CHART_VERSION.tgz" "$CHARTS_REGISTRY"; then
      return 0
    fi
    if ((attempt == attempts)); then
      echo "failed to push $name $CHART_VERSION after $attempts attempts" >&2
      return 1
    fi
    echo "push of $name $CHART_VERSION failed (attempt $attempt/$attempts), retrying in ${delay}s" >&2
    sleep "$delay"
    delay=$((delay * 2))
  done
}

_publish_chart_stamp() {
  yq -i '.version = strenv(CHART_VERSION) | .appVersion = strenv(CHART_APP_VERSION)' "$1/Chart.yaml"
}
