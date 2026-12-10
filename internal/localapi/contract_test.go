package localapi

import (
	"bytes"
	"encoding/json"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"
)

// fillContract sets every exported field to a non-zero value (strings carry their own JSON path),
// so the marshalled fixture shows every key the daemon can send, including omitempty ones.
func fillContract(v reflect.Value, path string) {
	switch v.Kind() {
	case reflect.String:
		v.SetString(path)
	case reflect.Bool:
		v.SetBool(true)
	case reflect.Int, reflect.Int8, reflect.Int16, reflect.Int32, reflect.Int64:
		v.SetInt(7)
	case reflect.Float32, reflect.Float64:
		v.SetFloat(1.5)
	case reflect.Pointer:
		v.Set(reflect.New(v.Type().Elem()))
		fillContract(v.Elem(), path)
	case reflect.Slice:
		s := reflect.MakeSlice(v.Type(), 1, 1)
		fillContract(s.Index(0), path+"[0]")
		v.Set(s)
	case reflect.Map:
		m := reflect.MakeMap(v.Type())
		val := reflect.New(v.Type().Elem()).Elem()
		fillContract(val, path+".k")
		m.SetMapIndex(reflect.ValueOf("k").Convert(v.Type().Key()), val)
		v.Set(m)
	case reflect.Struct:
		for i := 0; i < v.NumField(); i++ {
			f := v.Type().Field(i)
			if !f.IsExported() {
				continue
			}
			if f.Anonymous { // embedded struct: its keys are inlined
				fillContract(v.Field(i), path)
				continue
			}
			name, _, _ := strings.Cut(f.Tag.Get("json"), ",")
			if name == "-" {
				continue
			}
			if name == "" {
				name = f.Name
			}
			fillContract(v.Field(i), strings.TrimPrefix(path+"."+name, "."))
		}
	default:
		panic("fillContract: unsupported kind " + v.Kind().String() + " at " + path)
	}
}

// TestIPCContractFixtures pins the JSON the daemon sends to the UI (docs/IPC.md). The same files are read by the
// UI test `ipc_contract_fixtures_fill_every_field_the_ui_reads` (ui/src/ipc.rs), which fails when the UI expects a
// key that is not in them. Renaming or dropping a json tag here therefore turns one side or the other red.
func TestIPCContractFixtures(t *testing.T) {
	update := os.Getenv("UPDATE_IPC_FIXTURES") == "1"
	for _, c := range []struct {
		name string
		v    any
	}{
		{"me", &Me{}},
		{"sidebar", &Sidebar{}},
		{"my_tasks", &MyTasks{}},
		{"project", &ProjectView{}},
		{"task", &TaskDetail{}},
		{"inbox", &InboxPage{}},
		{"project_overview", &ProjectOverview{}},
		{"portfolio", &PortfolioDetail{}},
		{"team", &TeamDetail{}},
		{"user_profile", &UserProfile{}},
		{"project_customize", &ProjectCustomize{}},
	} {
		fillContract(reflect.ValueOf(c.v).Elem(), "")
		got, err := json.MarshalIndent(c.v, "", "  ")
		if err != nil {
			t.Fatalf("%s: %v", c.name, err)
		}
		got = append(got, '\n')
		path := filepath.Join("..", "..", "docs", "ipc-fixtures", c.name+".json")
		if update {
			if err := os.WriteFile(path, got, 0o644); err != nil {
				t.Fatal(err)
			}
			continue
		}
		want, err := os.ReadFile(path)
		if err != nil {
			t.Errorf("%s: %v (run UPDATE_IPC_FIXTURES=1 go test ./internal/localapi -run TestIPCContractFixtures)", c.name, err)
			continue
		}
		if !bytes.Equal(got, want) {
			t.Errorf("%s: the JSON the daemon sends changed.\n"+
				"If that is intended, change docs/IPC.md and the UI type in ui/src/ipc.rs in the same change, then run\n"+
				"  UPDATE_IPC_FIXTURES=1 go test ./internal/localapi -run TestIPCContractFixtures\n"+
				"and `cd ui && cargo test ipc_contract`.\n--- got\n%s", path, got)
		}
	}
}
