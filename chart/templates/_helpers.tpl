{{- define "app.selectorLabels" -}}
app.kubernetes.io/name: {{ .Chart.Name }}
app.kubernetes.io/instance: {{ .Release.Name | quote }}
{{- end }}

{{- /* The pods of one part: `web`, `worker` or `processor` */}}
{{- define "app.partLabels" -}}
{{ include "app.selectorLabels" .root }}
app.kubernetes.io/component: {{ .part }}
{{- end }}

{{- define "app.labels" -}}
{{ include "app.selectorLabels" . }}
app.kubernetes.io/managed-by: {{ .Release.Service }}
{{- end }}

{{- define "app.tag" -}}
{{ required "image.tag is required" (.Values.image.tag | default .Chart.AppVersion) }}
{{- end }}

{{- define "app.podSecurity" -}}
runAsNonRoot: true
runAsUser: 65532
runAsGroup: 65532
fsGroup: 65532
seccompProfile:
  type: RuntimeDefault
{{- end }}

{{- define "app.containerSecurity" -}}
allowPrivilegeEscalation: false
readOnlyRootFilesystem: true
capabilities:
  drop: [ALL]
{{- end }}

{{- define "app.env" -}}
{{- range $name, $value := .Values.env }}
{{- /* A setting left blank in a values file is null, which means unset. */}}
{{- if not (kindIs "invalid" $value) }}
- name: {{ $name }}
  {{- /* Helm reads numbers as floats, and `quote` alone would write 1e+06. */}}
  value: {{ kindIs "string" $value | ternary $value (toJson $value) | quote }}
{{- end }}
{{- end }}
{{- if .Values.processor.enabled }}
- name: PROCESSOR_URL
  value: {{ printf "http://%s-processor:3001" .Release.Name | quote }}
{{- end }}
{{- end }}

{{- define "app.placement" -}}
{{- with .Values.imagePullSecrets }}
imagePullSecrets:
  {{- toYaml . | nindent 2 }}
{{- end }}
{{- with .Values.nodeSelector }}
nodeSelector:
  {{- toYaml . | nindent 2 }}
{{- end }}
{{- end }}
