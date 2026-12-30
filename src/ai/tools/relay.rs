use laravel::ai::{
    self, Agent, FinishReason, Role, StepEvent, StepRequest, StepResponse, StepStream, TextProvider, ToolCall,
};
use laravel::stream::{self, StreamExt};
use serde_json::Value;

use crate::ai::agents::ExecutiveAssistantAgent;

/// Stands where a model would, and asks for the one tool that the voice asked for. The framework then runs it as it
/// does in the chat, with the same checks of its input, and nobody is contacted.
struct Relay {
    call: ToolCall,
}

impl TextProvider for Relay {
    async fn stream_step(&self, request: &StepRequest) -> laravel::Result<StepStream> {
        let mut response = StepResponse::text("", &request.provider, &request.model);
        let mut events = Vec::new();
        if request.messages.last().is_none_or(|last| last.role == Role::User) {
            response.tool_calls = vec![self.call.clone()];
            response.finish_reason = FinishReason::ToolCalls;
            events.push(Ok(StepEvent::ToolCall(self.call.clone())));
        }
        events.push(Ok(StepEvent::Finish(response)));

        Ok(stream::iter(events).boxed())
    }
}

/// ASST-C08: run one of the Assistant's tools for a voice call, and return what the voice is told.
pub async fn run(agent: ExecutiveAssistantAgent, id: &str, name: &str, arguments: Value) -> laravel::Result<String> {
    let call = ToolCall {
        id: id.to_owned(),
        name: name.to_owned(),
        arguments,
        result_id: None,
    };
    let response = agent
        .prompt(name)
        .provider(ai::custom_provider(Relay { call }))
        .model("relay")
        .max_steps(2)
        .await?;

    Ok(response
        .steps
        .first()
        .and_then(|step| step.tool_results.first())
        .map_or_else(
            || "The tool gave no answer.".to_owned(),
            |result| result.output.as_text(),
        ))
}
