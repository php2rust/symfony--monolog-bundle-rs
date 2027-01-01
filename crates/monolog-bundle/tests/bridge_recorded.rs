//! Replays `data/bridge.json` (`oracle/recorders/bridge.php`,
//! `scripts/record.sh bridge`): a compiled container with an event
//! dispatcher makes the classes of symfony/monolog-bridge, commands start
//! and end, and the console and the files get what they get in PHP.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the container and its class registry are shared (Arc)"
)]

use std::collections::BTreeMap;
use std::fs;
use std::sync::{Arc, LazyLock, Mutex};

use php2rs_compatibility_tools::value::value::{PhpObject, Thrown};
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use rstest::rstest;
use serde_json::Value as Json;
use symfony_console::application::SharedCommand;
use symfony_console::command::command::Command;
use symfony_console::console_events;
use symfony_console::event::console_command_event::ConsoleCommandEvent;
use symfony_console::event::console_event::ConsoleEvent;
use symfony_console::event::console_terminate_event::ConsoleTerminateEvent;
use symfony_console::event::event_output::EventOutput;
use symfony_console::input::input::Input;
use symfony_console::output::output::BufferedOutput;
use symfony_console::output::shared_output::SharedOutputRef;
use symfony_dependency_injection::bundle_support::service::add_class;
use symfony_dependency_injection::class_metadata::ClassRegistry;
use symfony_dependency_injection::compiler::{Pass, PassType};
use symfony_dependency_injection::loader::{SharedContainer, lock};
use symfony_dependency_injection::service_object::call_method;
use symfony_dependency_injection::{Definition, InvalidBehavior};
use symfony_event_dispatcher::EventObject;
use symfony_event_dispatcher::dependency_injection::{
    RegisterListenersPass, dispatcher_of, register_classes as register_dispatcher_classes,
};
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::{RequestHandle, RequestStack};
use symfony_http_foundation::request_stack_object::{self, RequestStackObject};

use crate::extension_recorded::CLASSES;
use crate::run_time_recorded::{container_with, directory, value};

static DATA: LazyLock<Json> =
    LazyLock::new(|| serde_json::from_str(include_str!("data/bridge.json")).expect("bridge.json"));

const EVENT_DISPATCHER: &str = "Symfony\\Component\\EventDispatcher\\EventDispatcher";

/// `new HttpException($status)`.
#[derive(Debug)]
struct HttpException(Value);

impl PhpObject for HttpException {
    fn class(&self) -> &'static str {
        "Symfony\\Component\\HttpKernel\\Exception\\HttpException"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        [
            "Symfony\\Component\\HttpKernel\\Exception\\HttpExceptionInterface",
            "Throwable",
        ]
        .contains(&class)
    }

    fn call_method(&self, name: &str, _: &[Value]) -> Option<Result<Value, Thrown>> {
        (name == "getStatusCode").then(|| Ok(self.0.clone()))
    }
}

fn container(case: &Json, directory: &str) -> SharedContainer {
    let mut classes = ClassRegistry::clone(&CLASSES);
    register_dispatcher_classes(&mut classes);
    add_class(&mut classes, request_stack_object::CLASS, &[], |_| {
        Ok(RequestStackObject::value(RequestStack::default()))
    });
    container_with(case, directory, Arc::new(classes), |container| {
        for (id, class) in [
            ("event_dispatcher", EVENT_DISPATCHER),
            ("request_stack", request_stack_object::CLASS),
        ] {
            let definition = Definition::new(Some(class), PhpArray::new());
            definition.set_public(true);
            container.set_definition(id, definition).expect(id);
        }
        container
            .add_compiler_pass(
                Pass::new(RegisterListenersPass::new()),
                PassType::BeforeOptimization,
                0,
            )
            .expect("the pass");
    })
}

/// The program of a case: its container and the outputs of its commands.
struct Program {
    container: SharedContainer,
    outputs: Vec<Arc<Mutex<BufferedOutput>>>,
    /// The commands that did not end, as indexes of `outputs`.
    running: Vec<usize>,
}

impl Program {
    fn get(&self, id: &str) -> Value {
        lock(&self.container)
            .get(id, InvalidBehavior::Exception)
            .expect(id)
            .expect("a service")
    }

    fn dispatch(&self, event: &mut dyn EventObject, name: &str) {
        dispatcher_of(&self.get("event_dispatcher"))
            .expect("the dispatcher")
            .dispatch(event, Some(name))
            .expect("dispatch()");
    }

    fn event(&self, output: usize) -> ConsoleEvent {
        let output = Arc::clone(&self.outputs[output]) as SharedOutputRef;
        let input = Input::array(PhpArray::new(), None).expect("the input");
        let command = Command::new(Some("run"), None).expect("the command");
        ConsoleEvent::new(
            Some(SharedCommand::new(command)),
            input,
            EventOutput::shared(output),
        )
    }

    fn run(&mut self, step: &Json) {
        match step[0].as_str().expect("a step") {
            "command" => {
                let output = BufferedOutput::new(step[1].as_i64(), false, None);
                let index = self.outputs.len();
                self.outputs.push(Arc::new(Mutex::new(output)));
                self.running.push(index);
                let mut event = ConsoleCommandEvent::new(self.event(index));
                self.dispatch(&mut event, console_events::COMMAND);
            }
            "terminate" => {
                let index = self.running.pop().expect("a command");
                let mut event = ConsoleTerminateEvent::new(self.event(index), 0, None);
                self.dispatch(&mut event, console_events::TERMINATE);
            }
            _ => {
                let status = &step[3]["status"];
                let context = if status.is_null() {
                    value(&step[3], "")
                } else {
                    let exception = HttpException(value(status, ""));
                    php_array!["exception" => Value::new_object(exception)].into()
                };
                let arguments = [value(&step[1], ""), value(&step[2], ""), context];
                call_method(&self.get("test.app"), "log", &arguments).expect("log()");
            }
        }
    }
}

/// A text with "TIME" in the place of the time at the start of each line.
fn without_times(text: &str) -> String {
    let is_time = |text: &str| {
        text.bytes().enumerate().all(|(at, byte)| match at {
            2 | 5 => byte == b':',
            _ => byte.is_ascii_digit(),
        })
    };
    text.split_inclusive('\n')
        .map(|line| match line.split_at_checked("00:00:00".len()) {
            Some((time, rest)) if is_time(time) => format!("TIME{rest}"),
            _ => line.to_owned(),
        })
        .collect()
}

#[rstest]
#[case::quiet("quiet")]
#[case::normal("normal")]
#[case::verbose("verbose")]
#[case::very_verbose("very_verbose")]
#[case::debug("debug")]
#[case::silent("silent")]
#[case::verbosity_levels("verbosity_levels")]
#[case::formatter_options("formatter_options")]
#[case::formatter_service("formatter_service")]
#[case::interactive_only("interactive_only")]
#[case::nested_command("nested_command")]
#[case::excluded_code("excluded_code")]
#[case::other_code("other_code")]
#[case::excluded_address("excluded_address")]
#[case::other_address("other_address")]
#[case::no_exception("no_exception")]
#[case::no_request("no_request")]
fn the_classes_of_the_bridge_write_what_they_write_in_php(#[case] name: &str) {
    let case = &DATA[name];
    let directory = directory(name);
    let mut program = Program {
        container: container(case, &directory.to_string_lossy()),
        outputs: Vec::new(),
        running: Vec::new(),
    };
    if let Some(path) = case["path"].as_str() {
        let stack = program.get("request_stack");
        let request = Request::create(path).expect("the request");
        RequestStackObject::stack(&stack)
            .expect("the stack")
            .push(RequestHandle::new(request));
    }

    for step in case["steps"].as_array().expect("the steps") {
        program.run(step);
    }
    call_method(
        &program.get("monolog.handler_lifecycle_manager"),
        "close",
        &[],
    )
    .expect("close()");

    let outputs: Vec<String> = program
        .outputs
        .iter()
        .map(|output| without_times(&output.lock().expect("the output").fetch()))
        .collect();
    let files: BTreeMap<String, String> = fs::read_dir(&directory)
        .expect("the directory")
        .map(|entry| {
            let entry = entry.expect("a file");
            let text = fs::read_to_string(entry.path()).expect("the text");
            (entry.file_name().to_string_lossy().into_owned(), text)
        })
        .collect();
    fs::remove_dir_all(&directory).expect("the directory is removed");
    assert_eq!(
        (&case["outputs"], &case["files"]),
        (&serde_json::json!(outputs), &serde_json::json!(files))
    );
}
