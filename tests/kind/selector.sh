export TF_VAR_workloads='["blue","green"]'
export TF_VAR_selected=blue
capture initial
terraform apply -input=false initial.plan
capture before
capture control
capture after -var=selected=green
"$binary" diff before.json after.json > switch.json
"$binary" diff before.json control.json > unchanged.json
node "$suite/selector.cjs"
