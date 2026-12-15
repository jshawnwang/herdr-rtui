// Vendored from roblouie/gameboy-emulator@3089bf8
// emulator/src/cpu/cpu.ts (ISC; see ../../UPSTREAM.md).
// TypeScript types stripped, imports rewritten to relative
// .js; local patches in ../../patches/. Do not edit by hand:
// re-vendor per UPSTREAM.md sync steps.
import { CpuRegisterCollection } from "./internal-registers/cpu-register-collection.js";
import { createCallAndReturnOperations } from "./operations/create-call-and-return-operations.js";
import { createInterruptOperations } from "./operations/create-interupt-operations.js";
import { createJumpOperations } from "./operations/create-jump-operations.js";
import { createRotateShiftOperations } from "./operations/create-rotate-shift-operations.js";
import { createGeneralPurposeOperations } from "./operations/create-general-purpose-operations.js";
import { Cartridge } from "../cartridge/cartridge.js";
import { createCbSubOperations } from "./operations/cb-operations/cb-operation.js";
import { createLogicalOperations } from "./operations/create-logical-operations.js";
import { createArithmeticOperations } from "./operations/create-arithmetic-operations.js";
import { createInputOutputOperations } from "./operations/create-input-output-operations.js";
export class CPU {
    constructor(bus, interruptController, timerController) {
        this.isInterruptMasterEnable = true;
        this.operations = [];
        this.cbSubOperationMap = [];
        // To keep the cpu file focused on operation and to organize the operations by type, separate methods have
        // been created in the /operations folder and are attached here.
        this.createInputOutputOperations = createInputOutputOperations;
        this.createArithmeticOperations = createArithmeticOperations;
        this.createLogicalOperations = createLogicalOperations;
        this.createRotateShiftOperations = createRotateShiftOperations;
        this.createJumpOperations = createJumpOperations;
        this.createGeneralPurposeOperations = createGeneralPurposeOperations;
        this.createCallAndReturnOperations = createCallAndReturnOperations;
        this.createInterruptOperations = createInterruptOperations;
        this.createCbSubOperations = createCbSubOperations;
        this.isHalted = false;
        this.isStopped = false;
        this.memory = bus;
        this.interruptController = interruptController;
        this.timerController = timerController;
        this.registers = new CpuRegisterCollection();
        this.createInputOutputOperations();
        this.createArithmeticOperations();
        this.createLogicalOperations();
        this.createRotateShiftOperations();
        this.createJumpOperations();
        this.createGeneralPurposeOperations();
        this.createCallAndReturnOperations();
        this.createInterruptOperations();
        this.createCbSubOperations();
        this.initialize();
    }
    initialize() {
        this.registers.programCounter.value = Cartridge.EntryPointOffset;
        this.registers.stackPointer.value = 0xfffe;
        this.registers.HL.value = 0x014d;
        this.registers.C.value = 0x13;
        this.registers.E.value = 0xD8;
        this.registers.A.value = 1;
        this.registers.F.value = 0xb0;
    }
    tick() {
        // herdr-rtui patch 0004: interrupt fast path + fetch inline.
        if ((this.interruptController.value & this.memory.interruptEnable) !== 0) {
            this.handleInterrupts();
        }
        if (this.isHalted) {
            this.timerController.updateTimers(4);
            return 4;
        }
        const pc = this.registers.programCounter;
        const operation = this.operations[this.memory.readByte(pc.value)];
        pc.value++;
        if (!operation) {
            throw new Error("unknown opcode at " + (pc.value - 1).toString(16));
        }
        operation.execute();
        this.timerController.updateTimers(operation.cycleTime);
        return operation.cycleTime;
    }
    reset() {
        this.registers.reset();
    }
    halt() {
        this.isHalted = true;
    }
    stop() {
        this.isStopped = true;
        this.timerController.writeDiv();
    }
    pushToStack(word) {
        this.registers.stackPointer.value -= 2;
        this.memory.writeWord(this.registers.stackPointer.value, word);
    }
    popFromStack() {
        const value = this.memory.readWord(this.registers.stackPointer.value);
        this.registers.stackPointer.value += 2;
        return value;
    }
    getOperation() {
        const operationIndex = this.memory.readByte(this.registers.programCounter.value);
        this.registers.programCounter.value++;
        const operation = this.operations[operationIndex];
        if (!operation) {
            const opCode = operationIndex.toString(16);
            const address = this.registers.programCounter.value.toString(16);
            throw new Error(`Operation ${opCode} at location ${address} not found.`);
        }
        return operation;
    }
    getInterruptEnableRegisterValue() {
        return this.memory.readByte(0xffff);
    }
    handleInterrupts() {
        // herdr-rtui patch 0004: cached IE (memory.ts).
        const firedInterrupts = this.interruptController.value & this.memory.interruptEnable;
        if (firedInterrupts > 0) {
            this.isHalted = false;
        }
        if (!this.isInterruptMasterEnable || firedInterrupts === 0) {
            return;
        }
        this.pushToStack(this.registers.programCounter.value);
        const interruptFlags = this.interruptController.getInterruptFlags(firedInterrupts);
        if (interruptFlags.isVerticalBlanking) {
            this.interruptController.clearVBlankInterruptRequest();
            this.registers.programCounter.value = CPU.VBlankInterruptAddress;
        }
        else if (interruptFlags.isLCDStatus) {
            this.interruptController.clearLcdStatusInterruptRequest();
            this.registers.programCounter.value = CPU.LCDStatusInterruptAddress;
        }
        else if (interruptFlags.isTimerOverflow) {
            this.interruptController.clearTimerOverflowInterruptRequest();
            this.registers.programCounter.value = CPU.TimerOverflowInterruptAddress;
        }
        else if (interruptFlags.isSerialTransferCompletion) {
            this.interruptController.clearSerialTransferInterruptRequest();
            this.registers.programCounter.value = CPU.SerialTransferCompletionInterruptAddress;
        }
        else if (interruptFlags.isP10P13NegativeEdge) {
            this.interruptController.clearP10P13NegativeEdgeInterruptRequest();
            this.registers.programCounter.value = CPU.P10P13InputSignalLowInterruptAddress;
        }
        this.isInterruptMasterEnable = false;
    }
    addOperation(operation) {
        if (this.operations[operation.byteDefinition]) {
            throw new Error(`Operation ${operation.byteDefinition.toString(2)} has already been defined`);
        }
        this.operations[operation.byteDefinition] = operation;
    }
    addCbOperation(operation) {
        if (this.cbSubOperationMap[operation.byteDefinition]) {
            throw new Error(`Operation ${operation.byteDefinition.toString(2)} has already been defined`);
        }
        this.cbSubOperationMap[operation.byteDefinition] = operation;
    }
}
CPU.OperatingHertz = 4194304;
CPU.VBlankInterruptAddress = 0x0040;
CPU.LCDStatusInterruptAddress = 0x0048;
CPU.TimerOverflowInterruptAddress = 0x0050;
CPU.SerialTransferCompletionInterruptAddress = 0x0058;
CPU.P10P13InputSignalLowInterruptAddress = 0x0060;
